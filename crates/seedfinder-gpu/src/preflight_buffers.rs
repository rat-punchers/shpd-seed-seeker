//! Reusable GPU storage/staging buffer pool and bind-group helpers for
//! Stage-A preflight dispatches (zero `unsafe`).

use core::mem::size_of;

use shpd_seedfinder_core::flat_abi::FlatRunState;

use crate::buffers::{create_staging_readback, create_storage_rw};
use crate::device::GpuError;

use super::plan::{OutputSlot, PreflightLayouts, PreflightParams};
use super::readback::FAST_INLINE_WORDS;

pub(crate) struct QuestBuffers {
    pub(crate) quest_out: wgpu::Buffer,
    pub(crate) bg_quests_compact: wgpu::BindGroup,
    pub(crate) bg_indirect_quest: wgpu::BindGroup,
}

pub(crate) struct VaultBuffers {
    pub(crate) pass2_out: wgpu::Buffer,
    pub(crate) bg_pass2_from_p1: wgpu::BindGroup,
    pub(crate) bg_pass2_from_quest: Option<wgpu::BindGroup>,
    pub(crate) bg_indirect_p2: wgpu::BindGroup,
}

pub(crate) struct StateBuffers {
    pub(crate) capacity: u32,
    pub(crate) states_buf: wgpu::Buffer,
    pub(crate) states_staging: wgpu::Buffer,
    pub(crate) bg_pack_p1: wgpu::BindGroup,
    pub(crate) bg_pack_quest: Option<wgpu::BindGroup>,
    pub(crate) bg_pack_vault: Option<wgpu::BindGroup>,
}

pub(crate) struct PreflightScratch {
    pub(crate) capacity: u32,
    pub(crate) params_buf: wgpu::Buffer,
    pub(crate) pass1_out: wgpu::Buffer,
    pub(crate) indirect_buf: wgpu::Buffer,
    pub(crate) survivors_staging: wgpu::Buffer,
    pub(crate) staging_words: usize,
    pub(crate) bg_pass1: wgpu::BindGroup,
    pub(crate) bg_indirect_p1: wgpu::BindGroup,
    pub(crate) quest: Option<QuestBuffers>,
    pub(crate) vault: Option<VaultBuffers>,
    pub(crate) states: Option<StateBuffers>,
}

fn bg(
    dev: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    bufs: &[&wgpu::Buffer],
) -> wgpu::BindGroup {
    let entries: Vec<_> = bufs
        .iter()
        .enumerate()
        .map(|(i, b)| wgpu::BindGroupEntry {
            binding: u32::try_from(i).expect("bind group index fits u32"),
            resource: b.as_entire_binding(),
        })
        .collect();
    dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
    })
}

fn missing(msg: &str) -> GpuError {
    GpuError::BufferReadback(msg.into())
}

impl PreflightScratch {
    pub(crate) fn new(dev: &wgpu::Device, l: &PreflightLayouts, capacity: u32) -> Self {
        let cap = capacity.max(64);
        let compact_bytes = (u64::from(cap) + 1) * 4;
        let params_buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shpd-stage-a-params"),
            size: size_of::<PreflightParams>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pass1_out = create_storage_rw(dev, "shpd-stage-a-pass1-out", compact_bytes);
        let indirect_buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shpd-stage-a-indirect"),
            size: 16,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::INDIRECT
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let staging_bytes = (FAST_INLINE_WORDS as u64) * 4;
        let survivors_staging =
            create_staging_readback(dev, "shpd-stage-a-survivors-staging", staging_bytes);
        let bg_pass1 = bg(dev, "stage-a-p1-bg", &l.pass1, &[&params_buf, &pass1_out]);
        let bg_indirect_p1 = bg(
            dev,
            "stage-a-ind-p1-bg",
            &l.indirect,
            &[&pass1_out, &indirect_buf],
        );
        Self {
            capacity: cap,
            params_buf,
            pass1_out,
            indirect_buf,
            survivors_staging,
            staging_words: FAST_INLINE_WORDS,
            bg_pass1,
            bg_indirect_p1,
            quest: None,
            vault: None,
            states: None,
        }
    }

    pub(crate) fn ensure_quest(&mut self, dev: &wgpu::Device, l: &PreflightLayouts) {
        if self.quest.is_some() {
            return;
        }
        let bytes = (u64::from(self.capacity) + 1) * 4;
        let quest_out = create_storage_rw(dev, "shpd-stage-a-quest-out", bytes);
        let (p, p1, ind) = (&self.params_buf, &self.pass1_out, &self.indirect_buf);
        let bg_quests_compact = bg(
            dev,
            "stage-a-qc-bg",
            &l.quests_compact,
            &[p, &quest_out, p1],
        );
        let bg_indirect_quest = bg(dev, "stage-a-ind-q-bg", &l.indirect, &[&quest_out, ind]);
        if let Some(v) = &mut self.vault {
            v.bg_pass2_from_quest = Some(bg(
                dev,
                "stage-a-p2-q-bg",
                &l.pass2,
                &[p, &quest_out, &v.pass2_out],
            ));
        }
        if let Some(st) = &mut self.states {
            st.bg_pack_quest = Some(bg(
                dev,
                "stage-a-pk-q-bg",
                &l.pack,
                &[p, &quest_out, &st.states_buf],
            ));
        }
        self.quest = Some(QuestBuffers {
            quest_out,
            bg_quests_compact,
            bg_indirect_quest,
        });
    }

    pub(crate) fn ensure_vault(&mut self, dev: &wgpu::Device, l: &PreflightLayouts) {
        if self.vault.is_some() {
            return;
        }
        let bytes = (u64::from(self.capacity) + 1) * 4;
        let pass2_out = create_storage_rw(dev, "shpd-stage-a-pass2-out", bytes);
        let (p, p1, ind) = (&self.params_buf, &self.pass1_out, &self.indirect_buf);
        let bg_pass2_from_p1 = bg(dev, "stage-a-p2-p1-bg", &l.pass2, &[p, p1, &pass2_out]);
        let bg_pass2_from_quest = self.quest.as_ref().map(|q| {
            bg(
                dev,
                "stage-a-p2-q-bg",
                &l.pass2,
                &[p, &q.quest_out, &pass2_out],
            )
        });
        let bg_indirect_p2 = bg(dev, "stage-a-ind-p2-bg", &l.indirect, &[&pass2_out, ind]);
        if let Some(st) = &mut self.states {
            st.bg_pack_vault = Some(bg(
                dev,
                "stage-a-pk-v-bg",
                &l.pack,
                &[p, &pass2_out, &st.states_buf],
            ));
        }
        self.vault = Some(VaultBuffers {
            pass2_out,
            bg_pass2_from_p1,
            bg_pass2_from_quest,
            bg_indirect_p2,
        });
    }

    pub(crate) fn ensure_staging(&mut self, dev: &wgpu::Device, min_words: usize) {
        if self.staging_words >= min_words {
            return;
        }
        let words = min_words.max(FAST_INLINE_WORDS);
        self.survivors_staging = create_staging_readback(
            dev,
            "shpd-stage-a-survivors-staging",
            (words as u64).saturating_mul(4),
        );
        self.staging_words = words;
    }

    pub(crate) fn ensure_states(&mut self, dev: &wgpu::Device, l: &PreflightLayouts, min_cap: u32) {
        let need = min_cap.max(64);
        if self.states.as_ref().is_some_and(|s| s.capacity >= need) {
            return;
        }
        let bytes = u64::from(need) * (size_of::<FlatRunState>() as u64);
        let states_buf = create_storage_rw(dev, "shpd-stage-a-states", bytes);
        let states_staging = create_staging_readback(dev, "shpd-stage-a-states-staging", bytes);
        let mk =
            |lbl, src: &wgpu::Buffer| bg(dev, lbl, &l.pack, &[&self.params_buf, src, &states_buf]);
        let bg_pack_p1 = mk("stage-a-pk-p1-bg", &self.pass1_out);
        let bg_pack_quest = self
            .quest
            .as_ref()
            .map(|q| mk("stage-a-pk-q-bg", &q.quest_out));
        let bg_pack_vault = self
            .vault
            .as_ref()
            .map(|v| mk("stage-a-pk-v-bg", &v.pass2_out));
        self.states = Some(StateBuffers {
            capacity: need,
            states_buf,
            states_staging,
            bg_pack_p1,
            bg_pack_quest,
            bg_pack_vault,
        });
    }

    pub(crate) fn final_output(&self, slot: OutputSlot) -> Result<&wgpu::Buffer, GpuError> {
        match slot {
            OutputSlot::Pass1 => Ok(&self.pass1_out),
            OutputSlot::Quest => self
                .quest
                .as_ref()
                .map(|q| &q.quest_out)
                .ok_or_else(|| missing("missing quest output buffer")),
            OutputSlot::Vault => self
                .vault
                .as_ref()
                .map(|v| &v.pass2_out)
                .ok_or_else(|| missing("missing vault pass2 buffer")),
        }
    }

    pub(crate) fn indirect_bg(&self, slot: OutputSlot) -> Result<&wgpu::BindGroup, GpuError> {
        match slot {
            OutputSlot::Pass1 => Ok(&self.bg_indirect_p1),
            OutputSlot::Quest => self
                .quest
                .as_ref()
                .map(|q| &q.bg_indirect_quest)
                .ok_or_else(|| missing("missing quest indirect bg")),
            OutputSlot::Vault => self
                .vault
                .as_ref()
                .map(|v| &v.bg_indirect_p2)
                .ok_or_else(|| missing("missing vault indirect bg")),
        }
    }

    pub(crate) fn pass2_bg(&self, from_quest: bool) -> Result<&wgpu::BindGroup, GpuError> {
        let v = self
            .vault
            .as_ref()
            .ok_or_else(|| missing("missing vault buffers"))?;
        if from_quest {
            v.bg_pass2_from_quest
                .as_ref()
                .ok_or_else(|| missing("missing pass2-from-quest bg"))
        } else {
            Ok(&v.bg_pass2_from_p1)
        }
    }

    pub(crate) fn pack_bg(&self, slot: OutputSlot) -> Result<&wgpu::BindGroup, GpuError> {
        let st = self
            .states
            .as_ref()
            .ok_or_else(|| missing("missing state buffers"))?;
        match slot {
            OutputSlot::Pass1 => Ok(&st.bg_pack_p1),
            OutputSlot::Quest => st
                .bg_pack_quest
                .as_ref()
                .ok_or_else(|| missing("missing pack quest bg")),
            OutputSlot::Vault => st
                .bg_pack_vault
                .as_ref()
                .ok_or_else(|| missing("missing pack vault bg")),
        }
    }
}
