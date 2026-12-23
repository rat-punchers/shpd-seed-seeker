// SPDX-License-Identifier: GPL-3.0-or-later

//! What the GPU acceleration row says and allows, worked out from the saved
//! preference, what the engine found out about this machine, and what the
//! current or last search reported.

use shpd_seedfinder_session::gpu::{GpuInfo, GpuReason, GpuState};

use super::search::SearchReport;

pub const TITLE: &str = "GPU acceleration";
pub const HELP: &str =
    "Speeds up searches your graphics chip can help with. Results stay the same.";
pub const TRY_AGAIN: &str = "Try Again";
const UNAVAILABLE: &str =
    "No supported graphics driver found. Installing your GPU's Vulkan driver may help.";
const DRIVER_PROBLEM: &str = "Stopped after a graphics driver problem. Searches use the CPU.";

/// The graphics chip's name as it appears in a sentence.
fn device_label(name: Option<&str>) -> &str {
    name.unwrap_or("Your GPU")
}

/// The live tag's tooltip, which screen readers read too.
pub fn tag_description(device: Option<&str>) -> String {
    format!(
        "{} is ruling out seeds that can't match.",
        device_label(device)
    )
}

/// How the switch stands, which is not always the saved preference. A running
/// search never locks it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Switch {
    On,
    Off,
    /// Shown off and insensitive: this machine has no usable GPU.
    Unavailable,
    /// This build has no GPU support, so there is no row at all.
    Hidden,
}

/// Everything the row shows, ready to be copied onto its widgets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RowView {
    pub switch: Switch,
    pub subtitle: String,
    pub can_retry: bool,
}

impl RowView {
    /// Why the switch is unavailable, for the group's description: a line in
    /// the row itself would be dimmed along with it.
    pub fn notice(&self) -> Option<&'static str> {
        (self.switch == Switch::Unavailable).then_some(UNAVAILABLE)
    }
}

/// The one situation the row describes.
enum Situation {
    /// Nothing to add to the help text: switched off, or not looked up yet.
    Quiet,
    Unavailable(GpuReason),
    Ready,
    Active {
        ended: bool,
    },
    Idle {
        ended: bool,
    },
    Failed(GpuReason),
}

pub struct GpuSetting {
    /// The saved preference. An unavailable GPU shows the switch off without
    /// changing this.
    enabled: bool,
    info: GpuInfo,
    search: Option<SearchReport>,
}

impl GpuSetting {
    pub const fn new() -> Self {
        Self {
            enabled: true,
            info: initial_info(cfg!(feature = "gpu")),
            search: None,
        }
    }

    pub const fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn set_info(&mut self, info: GpuInfo) {
        self.info = info;
    }

    pub const fn set_search(&mut self, search: Option<SearchReport>) {
        self.search = search;
    }

    /// Forgets a failure the user asked to try past, until the engine answers
    /// again.
    pub fn forget_failure(&mut self) {
        self.info = initial_info(true);
        self.search = None;
    }

    /// Whether the engine should be asked about this machine: it has not been
    /// asked yet, or the search has since found out something else.
    pub fn needs_info(&self) -> bool {
        if !self.enabled {
            return false;
        }
        let known = (self.info.state, self.info.reason);
        match self.search.map(|search| (search.state, search.reason)) {
            Some((GpuState::Active | GpuState::Idle, _)) => known.0 != GpuState::Idle,
            Some(found @ (GpuState::Failed | GpuState::Unavailable, _)) => known != found,
            Some((GpuState::Off | GpuState::Starting, _)) | None => known.0 == GpuState::Off,
        }
    }

    pub fn view(&self) -> RowView {
        let situation = self.situation();
        RowView {
            switch: match situation {
                Situation::Unavailable(GpuReason::NotBuilt) => Switch::Hidden,
                Situation::Unavailable(_) => Switch::Unavailable,
                _ if self.enabled => Switch::On,
                _ => Switch::Off,
            },
            subtitle: self
                .status_line(&situation)
                .unwrap_or_else(|| HELP.to_owned()),
            can_retry: matches!(
                situation,
                Situation::Failed(reason) if reason != GpuReason::CheckFailed
            ),
        }
    }

    fn situation(&self) -> Situation {
        // Having no usable GPU outranks the switch, which is shown off then.
        if self.info.state == GpuState::Unavailable {
            return Situation::Unavailable(self.info.reason);
        }
        if let Some(search) = self.search
            && search.state == GpuState::Unavailable
        {
            return Situation::Unavailable(search.reason);
        }
        if !self.enabled || self.info.state == GpuState::Off {
            return Situation::Quiet;
        }
        // The search knows better than an answer from before it: a driver can
        // fail under it, or work again on the engine's own second attempt.
        if let Some(SearchReport {
            state,
            reason,
            ended,
        }) = self.search
        {
            match state {
                GpuState::Active => return Situation::Active { ended },
                GpuState::Idle => return Situation::Idle { ended },
                GpuState::Failed => return Situation::Failed(reason),
                GpuState::Starting => return Situation::Ready,
                GpuState::Off | GpuState::Unavailable => {}
            }
        }
        if self.info.state == GpuState::Failed {
            Situation::Failed(self.info.reason)
        } else {
            Situation::Ready
        }
    }

    fn status_line(&self, situation: &Situation) -> Option<String> {
        let device = device_label(self.info.device_name.as_deref());
        Some(match *situation {
            Situation::Quiet | Situation::Unavailable(_) => return None,
            Situation::Ready => device.to_owned(),
            Situation::Active { ended: false } => format!("{device} · speeding up this search"),
            Situation::Active { ended: true } => format!("{device} · sped up the last search"),
            Situation::Idle { ended } => format!(
                "{device} · not used for {} search, because it wouldn't be faster",
                if ended { "the last" } else { "this" }
            ),
            Situation::Failed(GpuReason::CheckFailed) => {
                format!("{device} gave different results in a check, so searches use the CPU.")
            }
            Situation::Failed(_) => DRIVER_PROBLEM.to_owned(),
        })
    }
}

/// What is known before the engine was ever asked. A build without GPU
/// support needs no asking.
const fn initial_info(built: bool) -> GpuInfo {
    let (state, reason) = if built {
        (GpuState::Off, GpuReason::None)
    } else {
        (GpuState::Unavailable, GpuReason::NotBuilt)
    };
    GpuInfo {
        state,
        reason,
        device_name: None,
        backend: None,
    }
}

#[cfg(test)]
#[path = "setting_tests.rs"]
mod tests;
