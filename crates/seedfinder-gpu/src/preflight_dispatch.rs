//! Chunk dispatch, single-pass compute encoding, readback, and lockstep
//! sorting for Stage-A GPU preflight.

use core::mem::size_of;

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatRunState, FlatSeedBatchHeader};

use crate::device::{GpuContext, GpuError};

use super::buffers::PreflightScratch;
use super::plan::{DispatchPlan, OutputSlot, Pass1Mode, PreflightParams};
use super::readback::{FAST_INLINE_WORDS, map_staging_slice, read_survivors_from_slot};
use super::{GpuPreflightPipeline, GpuPreflightResult, INLINE_PACK_MAX_SEEDS, WORKGROUP_SIZE};

impl GpuPreflightPipeline {
    pub(super) fn encode_and_submit_chunk(
        &self,
        ctx: &GpuContext,
        scratch: &mut PreflightScratch,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
        inline_pack: bool,
    ) -> Result<(OutputSlot, Option<wgpu::SubmissionIndex>), GpuError> {
        let count = header.count;
        let plan = DispatchPlan::for_query(query);
        if matches!(plan.pass1, Pass1Mode::FastThenQuests) {
            scratch.ensure_quest(&ctx.device, &self.layouts);
        }
        if plan.run_vault {
            scratch.ensure_vault(&ctx.device, &self.layouts);
        }
        if inline_pack {
            scratch.ensure_states(&ctx.device, &self.layouts, count);
        }

        let params = PreflightParams {
            header: *header,
            query: *query,
            pack_flags: u32::from(plan.run_vault),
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
        if matches!(plan.pass1, Pass1Mode::FastThenQuests)
            && let Some(q) = &scratch.quest
        {
            enc.clear_buffer(&q.quest_out, 0, Some(4));
        }
        if plan.run_vault
            && let Some(v) = &scratch.vault
        {
            enc.clear_buffer(&v.pass2_out, 0, Some(4));
        }
        self.encode_compute_passes(&mut enc, ctx, scratch, count, plan, inline_pack)?;

        let final_out = scratch.final_output(plan.final_slot)?;
        let inline_words = (count as usize).saturating_add(1).min(FAST_INLINE_WORDS);
        enc.copy_buffer_to_buffer(
            final_out,
            0,
            &scratch.survivors_staging,
            0,
            (inline_words as u64) * 4,
        );
        let sub_idx = ctx.queue.submit(Some(enc.finish()));
        Ok((plan.final_slot, sub_idx))
    }

    pub(super) fn run_single_chunk(
        &self,
        ctx: &GpuContext,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
        emit_run_states: bool,
    ) -> Result<GpuPreflightResult, GpuError> {
        let count = header.count;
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

        let (final_slot, sub_idx) =
            self.encode_and_submit_chunk(ctx, scratch, header, query, inline_pack)?;
        let raw_survivors = read_survivors_from_slot(ctx, scratch, count, final_slot, sub_idx)?;
        if raw_survivors.is_empty() {
            return Ok(GpuPreflightResult::default());
        }
        let raw_states = if emit_run_states {
            self.read_back_states(ctx, scratch, raw_survivors.len(), final_slot, inline_pack)?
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
        plan: DispatchPlan,
        inline_pack: bool,
    ) -> Result<(), GpuError> {
        let from_quest = matches!(plan.pass1, Pass1Mode::FastThenQuests);
        let need_indirect = from_quest || plan.run_vault || inline_pack;
        let indirect = if need_indirect {
            Some(self.indirect_pipeline(ctx)?)
        } else {
            None
        };
        let quests_direct = if matches!(plan.pass1, Pass1Mode::QuestsDirect) {
            Some(self.quests_direct_pipeline(ctx)?)
        } else {
            None
        };
        let quests_compact = if from_quest {
            Some(self.quests_compact_pipeline(ctx)?)
        } else {
            None
        };
        let pass2 = if plan.run_vault {
            Some(self.pass2_pipeline(ctx)?)
        } else {
            None
        };
        let pack = if inline_pack {
            Some(self.pack_pipeline(ctx)?)
        } else {
            None
        };

        let workgroups = count.div_ceil(WORKGROUP_SIZE);
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("shpd-stage-a-compute"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, &ctx.luts.bind_group, &[]);

        match plan.pass1 {
            Pass1Mode::FastOnly => {
                pass.set_pipeline(&self.pass1_fast);
                pass.set_bind_group(1, &scratch.bg_pass1, &[]);
                pass.dispatch_workgroups(workgroups, 1, 1);
            }
            Pass1Mode::QuestsDirect => {
                if let Some(qd) = quests_direct {
                    pass.set_pipeline(qd);
                    pass.set_bind_group(1, &scratch.bg_pass1, &[]);
                    pass.dispatch_workgroups(workgroups, 1, 1);
                }
            }
            Pass1Mode::FastThenQuests => {
                let q = scratch
                    .quest
                    .as_ref()
                    .ok_or_else(|| GpuError::BufferReadback("missing quest buffers".into()))?;
                pass.set_pipeline(&self.pass1_fast);
                pass.set_bind_group(1, &scratch.bg_pass1, &[]);
                pass.dispatch_workgroups(workgroups, 1, 1);
                if let (Some(ind), Some(qc)) = (indirect, quests_compact) {
                    pass.set_pipeline(ind);
                    pass.set_bind_group(1, &scratch.bg_indirect_p1, &[]);
                    pass.dispatch_workgroups(1, 1, 1);

                    pass.set_pipeline(qc);
                    pass.set_bind_group(1, &q.bg_quests_compact, &[]);
                    pass.dispatch_workgroups_indirect(&scratch.indirect_buf, 0);
                }
            }
        }

        if plan.run_vault {
            let src_slot = if from_quest {
                OutputSlot::Quest
            } else {
                OutputSlot::Pass1
            };
            let ind_bg = scratch.indirect_bg(src_slot)?;
            let p2_bg = scratch.pass2_bg(from_quest)?;
            if let (Some(ind), Some(p2)) = (indirect, pass2) {
                pass.set_pipeline(ind);
                pass.set_bind_group(1, ind_bg, &[]);
                pass.dispatch_workgroups(1, 1, 1);

                pass.set_pipeline(p2);
                pass.set_bind_group(1, p2_bg, &[]);
                pass.dispatch_workgroups_indirect(&scratch.indirect_buf, 0);
            }
        }

        if inline_pack {
            let ind_bg = scratch.indirect_bg(plan.final_slot)?;
            let pack_bg = scratch.pack_bg(plan.final_slot)?;
            if let (Some(ind), Some(pk)) = (indirect, pack) {
                pass.set_pipeline(ind);
                pass.set_bind_group(1, ind_bg, &[]);
                pass.dispatch_workgroups(1, 1, 1);

                pass.set_pipeline(pk);
                pass.set_bind_group(1, pack_bg, &[]);
                pass.dispatch_workgroups_indirect(&scratch.indirect_buf, 0);
            }
        }
        Ok(())
    }

    fn read_back_states(
        &self,
        ctx: &GpuContext,
        scratch: &mut PreflightScratch,
        survivor_count: usize,
        final_slot: OutputSlot,
        already_packed: bool,
    ) -> Result<Vec<FlatRunState>, GpuError> {
        let n_u32 = u32::try_from(survivor_count)
            .map_err(|_| GpuError::BufferReadback("survivor count exceeds u32".into()))?;
        match final_slot {
            OutputSlot::Pass1 => {}
            OutputSlot::Quest => scratch.ensure_quest(&ctx.device, &self.layouts),
            OutputSlot::Vault => scratch.ensure_vault(&ctx.device, &self.layouts),
        }
        scratch.ensure_states(&ctx.device, &self.layouts, n_u32);
        let pack = if already_packed {
            None
        } else {
            Some(self.pack_pipeline(ctx)?)
        };
        let pack_bg = scratch.pack_bg(final_slot)?;
        let st = scratch
            .states
            .as_ref()
            .ok_or_else(|| GpuError::BufferReadback("missing state buffers".into()))?;
        let mut enc = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("shpd-stage-a-states-readback"),
            });
        if let Some(pk) = pack {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("shpd-stage-a-pack-deferred"),
                timestamp_writes: None,
            });
            pass.set_pipeline(pk);
            pass.set_bind_group(0, &ctx.luts.bind_group, &[]);
            pass.set_bind_group(1, pack_bg, &[]);
            pass.dispatch_workgroups(n_u32.div_ceil(WORKGROUP_SIZE), 1, 1);
        }
        let copy_bytes = u64::from(n_u32) * (size_of::<FlatRunState>() as u64);
        enc.copy_buffer_to_buffer(&st.states_buf, 0, &st.states_staging, 0, copy_bytes);
        let sub_idx = ctx.queue.submit(Some(enc.finish()));
        map_staging_slice(&ctx.device, &st.states_staging, survivor_count, sub_idx)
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
