//! Reusable GPU storage/staging buffer pool and bind-group helpers for
//! Stage-A preflight dispatches (zero `unsafe`).

use core::mem::size_of;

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
        let (p, p1) = (&self.params_buf, &self.pass1_out);
        let bg_pass2_from_p1 = bg(dev, "stage-a-p2-p1-bg", &l.pass2, &[p, p1, &pass2_out]);
        let bg_pass2_from_quest = self.quest.as_ref().map(|q| {
            bg(
                dev,
                "stage-a-p2-q-bg",
                &l.pass2,
                &[p, &q.quest_out, &pass2_out],
            )
        });
        self.vault = Some(VaultBuffers {
            pass2_out,
            bg_pass2_from_p1,
            bg_pass2_from_quest,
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

    /// Bind group that sizes the indirect dispatch reading Pass 1's output
    /// (`quest_out` when `from_quest`, else `pass1_out`).
    pub(crate) fn indirect_bg(&self, from_quest: bool) -> Result<&wgpu::BindGroup, GpuError> {
        if from_quest {
            self.quest
                .as_ref()
                .map(|q| &q.bg_indirect_quest)
                .ok_or_else(|| missing("missing quest indirect bg"))
        } else {
            Ok(&self.bg_indirect_p1)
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
}
