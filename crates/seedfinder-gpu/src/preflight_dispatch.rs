//! Chunk dispatch, compute pass encoding, readback, and lockstep sorting for
//! Stage-A GPU preflight.

use core::mem::size_of;

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatRunState, FlatSeedBatchHeader};

use crate::device::{GpuContext, GpuError};

use super::buffers::{PreflightParams, PreflightScratch, map_staging_slice};
use super::{
    GpuPreflightPipeline, GpuPreflightResult, INLINE_PACK_MAX_SEEDS, PACKED_INDEX_MASK,
    WORKGROUP_SIZE,
};

impl GpuPreflightPipeline {
    pub(super) fn run_single_chunk(
        &self,
        ctx: &GpuContext,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
        emit_run_states: bool,
    ) -> Result<GpuPreflightResult, GpuError> {
        let count = header.count;
        let run_vault = (query.flags & FlatPreflightQuery::FLAG_CHECK_VAULT_SUPERSET) != 0
            && (query.flags & FlatPreflightQuery::FLAG_TRINKET_SELECTED_KNOWN) != 0;
        let state_bytes = u64::from(count) * (size_of::<FlatRunState>() as u64);
        let inline_pack = emit_run_states
            && count <= INLINE_PACK_MAX_SEEDS
            && state_bytes <= ctx.info.max_storage_buffer_binding_size;

        let mut guard = self
            .scratch
            .lock()
            .map_err(|_| GpuError::BufferReadback("preflight scratch lock poisoned".into()))?;
        if guard.as_ref().is_none_or(|s| s.capacity < count) {
            *guard = Some(PreflightScratch::new(&ctx.device, &self.layouts, count));
        }
        let scratch = guard
            .as_mut()
            .ok_or_else(|| GpuError::BufferReadback("missing preflight scratch".into()))?;
        if inline_pack {
            scratch.ensure_states(&ctx.device, &self.layouts, count);
        }

        let params = PreflightParams {
            header: *header,
            query: *query,
            pack_flags: u32::from(run_vault),
            _pad: [0; 3],
        };
        ctx.queue
            .write_buffer(&scratch.params_buf, 0, bytemuck::bytes_of(&params));

        let mut enc = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("shpd-stage-a-encoder"),
            });
        enc.clear_buffer(&scratch.pass1_out, 0, Some(4));
        if run_vault {
            enc.clear_buffer(&scratch.pass2_out, 0, Some(4));
        }
        self.encode_compute_passes(&mut enc, ctx, scratch, count, run_vault, inline_pack);

        let final_out = if run_vault {
            &scratch.pass2_out
        } else {
            &scratch.pass1_out
        };
        let copy_words = (count as usize) + 1;
        enc.copy_buffer_to_buffer(
            final_out,
            0,
            &scratch.survivors_staging,
            0,
            (copy_words as u64) * 4,
        );
        ctx.queue.submit(Some(enc.finish()));

        let raw: Vec<u32> = map_staging_slice(&ctx.device, &scratch.survivors_staging, copy_words)?;
        let n = (raw[0] as usize).min(count as usize);
        if n == 0 {
            return Ok(GpuPreflightResult::default());
        }
        let raw_survivors: Vec<u32> = raw[1..=n].iter().map(|&w| w & PACKED_INDEX_MASK).collect();

        let raw_states = if emit_run_states {
            self.read_back_states(ctx, scratch, n, run_vault, inline_pack)?
        } else {
            Vec::new()
        };
        drop(guard);

        Ok(sort_preflight_output(raw_survivors, raw_states))
    }

    fn encode_compute_passes(
        &self,
        enc: &mut wgpu::CommandEncoder,
        ctx: &GpuContext,
        scratch: &PreflightScratch,
        count: u32,
        run_vault: bool,
        inline_pack: bool,
    ) {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("shpd-stage-a-compute"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, &ctx.luts.bind_group, &[]);
        pass.set_pipeline(&self.pass1);
        pass.set_bind_group(1, &scratch.bg_pass1, &[]);
        pass.dispatch_workgroups(count.div_ceil(WORKGROUP_SIZE), 1, 1);

        if run_vault {
            pass.set_pipeline(&self.indirect);
            pass.set_bind_group(1, &scratch.bg_indirect_p1, &[]);
            pass.dispatch_workgroups(1, 1, 1);

            pass.set_pipeline(&self.pass2);
            pass.set_bind_group(1, &scratch.bg_pass2, &[]);
            pass.dispatch_workgroups_indirect(&scratch.indirect_buf, 0);
        }

        if inline_pack {
            let ind_bg = if run_vault {
                &scratch.bg_indirect_p2
            } else {
                &scratch.bg_indirect_p1
            };
            pass.set_pipeline(&self.indirect);
            pass.set_bind_group(1, ind_bg, &[]);
            pass.dispatch_workgroups(1, 1, 1);

            if let Some(st) = &scratch.states {
                let pack_bg = if run_vault {
                    &st.bg_pack_p2
                } else {
                    &st.bg_pack_p1
                };
                pass.set_pipeline(&self.pack);
                pass.set_bind_group(1, pack_bg, &[]);
                pass.dispatch_workgroups_indirect(&scratch.indirect_buf, 0);
            }
        }
    }

    fn read_back_states(
        &self,
        ctx: &GpuContext,
        scratch: &mut PreflightScratch,
        survivor_count: usize,
        run_vault: bool,
        already_packed: bool,
    ) -> Result<Vec<FlatRunState>, GpuError> {
        let n_u32 = u32::try_from(survivor_count)
            .map_err(|_| GpuError::BufferReadback("survivor count exceeds u32".into()))?;
        scratch.ensure_states(&ctx.device, &self.layouts, n_u32);
        let st = scratch
            .states
            .as_ref()
            .ok_or_else(|| GpuError::BufferReadback("missing state buffers".into()))?;
        let mut enc = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("shpd-stage-a-states-readback"),
            });
        if !already_packed {
            let pack_bg = if run_vault {
                &st.bg_pack_p2
            } else {
                &st.bg_pack_p1
            };
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("shpd-stage-a-pack-deferred"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pack);
            pass.set_bind_group(0, &ctx.luts.bind_group, &[]);
            pass.set_bind_group(1, pack_bg, &[]);
            pass.dispatch_workgroups(n_u32.div_ceil(WORKGROUP_SIZE), 1, 1);
        }
        let copy_bytes = u64::from(n_u32) * (size_of::<FlatRunState>() as u64);
        enc.copy_buffer_to_buffer(&st.states_buf, 0, &st.states_staging, 0, copy_bytes);
        ctx.queue.submit(Some(enc.finish()));
        map_staging_slice(&ctx.device, &st.states_staging, survivor_count)
    }
}

fn sort_preflight_output(
    mut survivors: Vec<u32>,
    run_states: Vec<FlatRunState>,
) -> GpuPreflightResult {
    if run_states.is_empty() {
        survivors.sort_unstable();
        return GpuPreflightResult {
            survivors,
            run_states,
        };
    }
    let mut order: Vec<usize> = (0..survivors.len()).collect();
    order.sort_unstable_by_key(|&i| survivors[i]);
    let sorted_survivors = order.iter().map(|&i| survivors[i]).collect();
    let sorted_states = order.iter().map(|&i| run_states[i]).collect();
    GpuPreflightResult {
        survivors: sorted_survivors,
        run_states: sorted_states,
    }
}
