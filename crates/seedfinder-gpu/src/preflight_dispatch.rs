//! Chunk dispatch, single-pass compute encoding and survivor readback for
//! Stage-A GPU preflight.

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};

use crate::device::{GpuContext, GpuError};

use super::buffers::PreflightScratch;
use super::plan::{DispatchPlan, OutputSlot, Pass1Mode, PreflightParams};
use super::readback::{FAST_INLINE_WORDS, read_survivors_from_slot};
use super::{GpuPreflightPipeline, WORKGROUP_SIZE};

impl GpuPreflightPipeline {
    pub(super) fn encode_and_submit_chunk(
        &self,
        ctx: &GpuContext,
        scratch: &mut PreflightScratch,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
    ) -> Result<(OutputSlot, Option<wgpu::SubmissionIndex>), GpuError> {
        let count = header.count;
        let plan = DispatchPlan::for_query(query);
        if matches!(plan.pass1, Pass1Mode::FastThenQuests) {
            scratch.ensure_quest(&ctx.device, &self.layouts);
        }
        if plan.run_vault {
            scratch.ensure_vault(&ctx.device, &self.layouts);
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
        self.encode_compute_passes(&mut enc, ctx, scratch, count, plan)?;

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
    ) -> Result<Vec<u32>, GpuError> {
        let count = header.count;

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

        let (final_slot, sub_idx) = self.encode_and_submit_chunk(ctx, scratch, header, query)?;
        let mut survivors = read_survivors_from_slot(ctx, scratch, count, final_slot, sub_idx)?;
        drop(guard);

        survivors.sort_unstable();
        Ok(survivors)
    }

    fn encode_compute_passes(
        &self,
        enc: &mut wgpu::CommandEncoder,
        ctx: &GpuContext,
        scratch: &PreflightScratch,
        count: u32,
        plan: DispatchPlan,
    ) -> Result<(), GpuError> {
        let from_quest = matches!(plan.pass1, Pass1Mode::FastThenQuests);
        let need_indirect = from_quest || plan.run_vault;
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
            let ind_bg = scratch.indirect_bg(from_quest)?;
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

        Ok(())
    }
}
