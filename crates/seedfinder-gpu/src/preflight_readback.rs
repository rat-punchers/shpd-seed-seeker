//! Inline-prefix (`16 KiB`) and on-demand tail-copy GPU staging readback
//! helpers for Stage-A preflight (`SubmissionIndex`-scoped polling, zero
//! `unsafe`).

use core::mem::size_of;
use std::sync::mpsc;

use bytemuck::Pod;

use crate::device::{GpuContext, GpuError};

use super::PACKED_INDEX_MASK;
use super::buffers::PreflightScratch;
use super::plan::OutputSlot;

/// Inline survivor prefix copied inside the compute command buffer:
/// `1` count word + `4,095` compacted survivor offsets = exact `16 KiB`
/// (`MAP_ALIGNMENT` and 4 KiB page aligned). Batches with `> 4,095` survivors
/// issue an exact on-demand second copy for only the remaining tail words.
pub(crate) const FAST_INLINE_WORDS: usize = 4_096;
pub(crate) const FAST_INLINE_SURVIVORS: usize = FAST_INLINE_WORDS - 1;

/// Polls until `sub_idx` (or all work when `None`) completes, maps `count`
/// elements of `T: Pod`, invokes `f` on the mapped slice, and always unmaps.
pub(crate) fn poll_and_map<T: Pod, R, F>(
    device: &wgpu::Device,
    staging: &wgpu::Buffer,
    count: usize,
    sub_idx: Option<wgpu::SubmissionIndex>,
    f: F,
) -> Result<R, GpuError>
where
    F: FnOnce(&[T]) -> R,
{
    let byte_len = count
        .checked_mul(size_of::<T>())
        .ok_or_else(|| GpuError::BufferReadback("staging readback byte overflow".into()))?;
    let copy_len = u64::try_from(byte_len)
        .map_err(|_| GpuError::BufferReadback("staging readback byte len exceeds u64".into()))?;
    let slice = staging.slice(0..copy_len);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let poll = match sub_idx {
        Some(idx) => wgpu::PollType::Wait {
            submission_index: Some(idx),
            timeout: None,
        },
        None => wgpu::PollType::wait_indefinitely(),
    };
    device
        .poll(poll)
        .map_err(|err| GpuError::BufferReadback(format!("device poll failed: {err}")))?;
    rx.recv()
        .map_err(|err| GpuError::BufferReadback(format!("map callback closed: {err}")))?
        .map_err(|err| GpuError::BufferReadback(format!("buffer map failed: {err}")))?;
    let out = match slice.get_mapped_range() {
        Ok(view) => Ok(f(bytemuck::cast_slice::<u8, T>(&view))),
        Err(err) => Err(GpuError::BufferReadback(format!(
            "get_mapped_range failed: {err}"
        ))),
    };
    staging.unmap();
    out
}

/// Maps `count` elements of `T: Pod` from `staging` into a host `Vec<T>`.
pub(crate) fn map_staging_slice<T: Pod>(
    device: &wgpu::Device,
    staging: &wgpu::Buffer,
    count: usize,
    sub_idx: Option<wgpu::SubmissionIndex>,
) -> Result<Vec<T>, GpuError> {
    if count == 0 {
        return Ok(Vec::new());
    }
    poll_and_map(device, staging, count, sub_idx, |items: &[T]| {
        items.to_vec()
    })
}

/// Reads compacted survivors from a completed slot using the `16 KiB` inline
/// prefix and, only when `n > 4,095`, an exact on-demand second tail copy.
pub(crate) fn read_survivors_from_slot(
    ctx: &GpuContext,
    scratch: &mut PreflightScratch,
    count: u32,
    final_slot: OutputSlot,
    sub_idx: Option<wgpu::SubmissionIndex>,
) -> Result<Vec<u32>, GpuError> {
    let inline_words = (count as usize).saturating_add(1).min(FAST_INLINE_WORDS);
    let (n, mut out) = poll_and_map(
        &ctx.device,
        &scratch.survivors_staging,
        inline_words,
        sub_idx,
        |words: &[u32]| {
            let n = (words[0] as usize).min(count as usize);
            if n == 0 {
                return (0, Vec::new());
            }
            let head = n.min(FAST_INLINE_SURVIVORS);
            let mut buf = Vec::with_capacity(n);
            buf.extend(words[1..=head].iter().map(|&w| w & PACKED_INDEX_MASK));
            (n, buf)
        },
    )?;
    if n <= FAST_INLINE_SURVIVORS {
        return Ok(out);
    }
    let tail_words = n - FAST_INLINE_SURVIVORS;
    scratch.ensure_staging(&ctx.device, tail_words);
    let final_out = scratch.final_output(final_slot)?;
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("shpd-stage-a-tail-readback"),
        });
    enc.copy_buffer_to_buffer(
        final_out,
        (FAST_INLINE_WORDS as u64) * 4,
        &scratch.survivors_staging,
        0,
        (tail_words as u64) * 4,
    );
    let tail_sub = ctx.queue.submit(Some(enc.finish()));
    poll_and_map(
        &ctx.device,
        &scratch.survivors_staging,
        tail_words,
        tail_sub,
        |words: &[u32]| {
            out.extend(words.iter().map(|&w| w & PACKED_INDEX_MASK));
        },
    )?;
    Ok(out)
}
