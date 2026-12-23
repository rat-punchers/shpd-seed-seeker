//! Double-buffered asynchronous Stage-A GPU preflight stream (`2` independent
//! scratch slots) enabling GPU batch `N+1` to run in parallel with CPU
//! verification of batch `N` and eliminating inter-batch queue drain bubbles.

use std::time::Duration;

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};

use crate::device::{GPU_BATCH_TIMEOUT, GpuContext, GpuError};

use super::GpuPreflightPipeline;
use super::buffers::PreflightScratch;
use super::plan::OutputSlot;
use super::readback::read_survivors_from_slot;

/// Handle to one Stage-A GPU preflight batch currently in flight.
///
/// Created by [`GpuPreflightStream::submit`] and finalized by
/// [`GpuPreflightStream::finish`]. Dropping a ticket without calling `finish`
/// (e.g., on early stop or Ctrl+C) leaves no staging buffer mapped.
pub struct PendingPreflightBatch {
    slot: Option<usize>,
    count: u32,
    final_slot: OutputSlot,
    sub_idx: Option<wgpu::SubmissionIndex>,
    immediate: Option<Vec<u32>>,
}

/// Double-buffered asynchronous Stage-A preflight runner owning `2` disjoint
/// GPU scratch buffer sets so batch `N+1` can be submitted before waiting on
/// batch `N`.
pub struct GpuPreflightStream<'a> {
    ctx: &'a GpuContext,
    pipeline: &'a GpuPreflightPipeline,
    slots: [Option<PreflightScratch>; 2],
    in_flight: [bool; 2],
    next_slot: usize,
}

impl<'a> GpuPreflightStream<'a> {
    /// Creates an empty stream; GPU scratch slots allocate lazily on first
    /// submission (`1` slot if only one batch runs, `2` slots when pipelined).
    #[must_use]
    pub const fn new(ctx: &'a GpuContext, pipeline: &'a GpuPreflightPipeline) -> Self {
        Self {
            ctx,
            pipeline,
            slots: [None, None],
            in_flight: [false, false],
            next_slot: 0,
        }
    }

    /// Encodes and submits a Stage-A survivor-only batch into the next free
    /// scratch slot without blocking for GPU completion.
    ///
    /// # Errors
    /// Returns [`GpuError::BufferReadback`] if both stream slots are already
    /// in flight, or [`GpuError::ShaderValidation`] if lazy shader compilation
    /// fails.
    pub fn submit(
        &mut self,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
    ) -> Result<PendingPreflightBatch, GpuError> {
        self.ctx.check_device_fault()?;
        if header.count == 0 || (query.flags & FlatPreflightQuery::FLAG_UNSATISFIABLE) != 0 {
            return Ok(PendingPreflightBatch {
                slot: None,
                count: 0,
                final_slot: OutputSlot::Pass1,
                sub_idx: None,
                immediate: Some(Vec::new()),
            });
        }
        if header.count > GpuPreflightPipeline::max_chunk_seeds(self.ctx) {
            let mut survivors = self
                .pipeline
                .run_preflight_batch_with_options(self.ctx, header, query, false)?
                .survivors;
            survivors.sort_unstable();
            return Ok(PendingPreflightBatch {
                slot: None,
                count: header.count,
                final_slot: OutputSlot::Pass1,
                sub_idx: None,
                immediate: Some(survivors),
            });
        }

        let slot = self.next_slot;
        if self.in_flight[slot] {
            return Err(GpuError::BufferReadback(
                "all 2 preflight stream slots are already in flight".into(),
            ));
        }
        if self.slots[slot]
            .as_ref()
            .is_none_or(|s| s.capacity < header.count)
        {
            self.slots[slot] = Some(PreflightScratch::new(
                &self.ctx.device,
                &self.pipeline.layouts,
                header.count,
            ));
        }
        let scratch = self.slots[slot]
            .as_mut()
            .ok_or_else(|| GpuError::BufferReadback("missing preflight stream slot".into()))?;
        let (final_slot, sub_idx) = self
            .pipeline
            .encode_and_submit_chunk(self.ctx, scratch, header, query, false)?;
        self.in_flight[slot] = true;
        self.next_slot = 1 - slot;

        Ok(PendingPreflightBatch {
            slot: Some(slot),
            count: header.count,
            final_slot,
            sub_idx,
            immediate: None,
        })
    }

    /// Waits solely for `pending`'s submission index (without stalling on any
    /// later batch in the alternate slot), reads back the surviving offsets,
    /// and returns them in deterministic ascending order.
    ///
    /// # Errors
    /// Returns [`GpuError::BufferReadback`] if device polling or mapping fails.
    pub fn finish(&mut self, pending: PendingPreflightBatch) -> Result<Vec<u32>, GpuError> {
        if let Some(immediate) = pending.immediate {
            return Ok(immediate);
        }
        let slot = pending.slot.ok_or_else(|| {
            GpuError::BufferReadback("missing slot index on pending batch".into())
        })?;
        self.in_flight[slot] = false;
        let scratch = self.slots[slot]
            .as_mut()
            .ok_or_else(|| GpuError::BufferReadback("missing preflight stream slot".into()))?;
        let mut survivors = read_survivors_from_slot(
            self.ctx,
            scratch,
            pending.count,
            pending.final_slot,
            pending.sub_idx,
        )?;
        survivors.sort_unstable();
        Ok(survivors)
    }

    /// Releases `pending`'s slot after its GPU submission drains within
    /// [`GPU_BATCH_TIMEOUT`], allowing the stream to be reused cleanly.
    ///
    /// # Errors
    /// Returns [`GpuError::Timeout`], [`GpuError::DeviceLost`], or
    /// [`GpuError::BufferReadback`] if polling fails.
    pub fn discard(&mut self, pending: PendingPreflightBatch) -> Result<(), GpuError> {
        self.discard_with_timeout(pending, GPU_BATCH_TIMEOUT)
    }

    /// Releases `pending`'s slot after waiting up to `timeout` for its GPU
    /// submission to drain.
    ///
    /// # Errors
    /// Returns [`GpuError::Timeout`], [`GpuError::DeviceLost`], or
    /// [`GpuError::BufferReadback`] if polling fails.
    pub fn discard_with_timeout(
        &mut self,
        pending: PendingPreflightBatch,
        timeout: Duration,
    ) -> Result<(), GpuError> {
        if let Some(slot) = pending.slot {
            if let Some(sub_idx) = pending.sub_idx {
                match self.ctx.device.poll(wgpu::PollType::Wait {
                    submission_index: Some(sub_idx),
                    timeout: Some(timeout),
                }) {
                    Ok(_) => {}
                    Err(wgpu::PollError::Timeout) => {
                        return Err(GpuError::Timeout(format!(
                            "GPU discard poll exceeded {}ms timeout",
                            timeout.as_millis()
                        )));
                    }
                    Err(err) => {
                        self.ctx.check_device_fault()?;
                        return Err(GpuError::BufferReadback(format!(
                            "device poll failed: {err}"
                        )));
                    }
                }
            }
            self.in_flight[slot] = false;
        }
        self.ctx.check_device_fault()
    }
}
