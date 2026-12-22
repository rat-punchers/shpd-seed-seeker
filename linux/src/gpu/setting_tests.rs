// SPDX-License-Identifier: GPL-3.0-or-later

use shpd_seedfinder_session::gpu::{GpuInfo, GpuReason, GpuState};

use super::{GpuSetting, HELP, RowView, Switch, initial_info, tag_description};
use crate::gpu::search::SearchReport;

const DEVICE: &str = "AMD Radeon RX 6600";
const DRIVER_PROBLEM: &str = "Stopped after a graphics driver problem. Searches use the CPU.";
const DRIVER_REASONS: [GpuReason; 4] = [
    GpuReason::InitFailed,
    GpuReason::DeviceLost,
    GpuReason::TimedOut,
    GpuReason::CrashedLastRun,
];

fn info(state: GpuState, reason: GpuReason) -> GpuInfo {
    GpuInfo {
        state,
        reason,
        device_name: Some(DEVICE.to_owned()),
        backend: Some("vulkan"),
    }
}

fn ready() -> GpuInfo {
    info(GpuState::Idle, GpuReason::None)
}

const fn report(state: GpuState, reason: GpuReason, ended: bool) -> SearchReport {
    SearchReport {
        state,
        reason,
        ended,
    }
}

/// A switched-on setting that knows `info` and has seen `search`.
fn setting(info: GpuInfo, search: Option<SearchReport>) -> GpuSetting {
    GpuSetting {
        enabled: true,
        info,
        search,
    }
}

/// The row as it looks when only its subtitle differs from an idle switch.
fn enabled_row(subtitle: &str) -> RowView {
    RowView {
        switch: Switch::On,
        subtitle: subtitle.to_owned(),
        can_retry: false,
    }
}

#[test]
fn before_the_engine_is_asked_only_the_help_text_shows() {
    let unknown = setting(initial_info(true), None);
    assert_eq!(unknown.view(), enabled_row(HELP));
    assert_eq!(
        HELP,
        "Speeds up searches your graphics chip can help with. Results stay the same."
    );
    // A search that is already running changes nothing until the answer is in.
    let active = report(GpuState::Active, GpuReason::None, false);
    assert_eq!(
        setting(initial_info(true), Some(active)).view(),
        enabled_row(HELP)
    );
}

#[test]
fn a_switch_that_is_off_says_nothing_about_the_device() {
    for known in [ready(), info(GpuState::Failed, GpuReason::DeviceLost)] {
        let mut off = setting(known, Some(report(GpuState::Active, GpuReason::None, true)));
        off.set_enabled(false);
        assert_eq!(
            off.view(),
            RowView {
                switch: Switch::Off,
                ..enabled_row(HELP)
            }
        );
    }
}

#[test]
fn a_working_gpu_is_named_and_says_what_it_does_for_the_search() {
    assert_eq!(setting(ready(), None).view(), enabled_row(DEVICE));
    for (state, reason, ended, line) in [
        (
            GpuState::Starting,
            GpuReason::None,
            false,
            "AMD Radeon RX 6600",
        ),
        (
            GpuState::Active,
            GpuReason::None,
            false,
            "AMD Radeon RX 6600 · speeding up this search",
        ),
        (
            GpuState::Active,
            GpuReason::None,
            true,
            "AMD Radeon RX 6600 · sped up the last search",
        ),
        (
            GpuState::Idle,
            GpuReason::NoFilters,
            false,
            "AMD Radeon RX 6600 · not used for this search, because it wouldn't be faster",
        ),
        (
            GpuState::Idle,
            GpuReason::LowGain,
            true,
            "AMD Radeon RX 6600 · not used for the last search, because it wouldn't be faster",
        ),
    ] {
        let search = report(state, reason, ended);
        assert_eq!(setting(ready(), Some(search)).view(), enabled_row(line));
    }
}

#[test]
fn a_nameless_device_is_your_gpu() {
    let nameless = GpuInfo {
        device_name: None,
        ..ready()
    };
    assert_eq!(setting(nameless, None).view().subtitle, "Your GPU");
    assert_eq!(
        tag_description(None),
        "Your GPU is ruling out seeds that can't match."
    );
    assert_eq!(
        tag_description(Some(DEVICE)),
        "AMD Radeon RX 6600 is ruling out seeds that can't match."
    );
}

#[test]
fn driver_problems_offer_another_try_wherever_they_were_found() {
    for reason in DRIVER_REASONS {
        let expected = RowView {
            can_retry: true,
            ..enabled_row(DRIVER_PROBLEM)
        };
        let probed = setting(info(GpuState::Failed, reason), None);
        assert_eq!(probed.view(), expected, "{reason:?}");
        for ended in [false, true] {
            let live = report(GpuState::Failed, reason, ended);
            assert_eq!(setting(ready(), Some(live)).view(), expected, "{reason:?}");
        }
    }
}

#[test]
fn a_failed_check_names_the_device_and_offers_no_retry() {
    let mismatch = "AMD Radeon RX 6600 gave different results in a check, so searches use the CPU.";
    let failed = info(GpuState::Failed, GpuReason::CheckFailed);
    assert_eq!(setting(failed, None).view(), enabled_row(mismatch));
    let live = report(GpuState::Failed, GpuReason::CheckFailed, false);
    assert_eq!(setting(ready(), Some(live)).view(), enabled_row(mismatch));
}

#[test]
fn without_a_usable_gpu_the_row_is_off_but_the_preference_is_kept() {
    let expected = RowView {
        switch: Switch::Unavailable,
        ..enabled_row(HELP)
    };
    assert_eq!(
        expected.notice(),
        Some("No supported graphics driver found. Installing your GPU's Vulkan driver may help.")
    );
    assert_eq!(enabled_row(HELP).notice(), None);
    for reason in [GpuReason::NoAdapter, GpuReason::SoftwareOnly] {
        let probed = setting(info(GpuState::Unavailable, reason), None);
        assert_eq!(probed.view(), expected);
        assert!(probed.enabled);
        let live = report(GpuState::Unavailable, reason, false);
        assert_eq!(setting(initial_info(true), Some(live)).view(), expected);
    }
}

#[test]
fn a_build_without_gpu_support_hides_the_row() {
    let view = setting(initial_info(false), None).view();
    assert_eq!(view.switch, Switch::Hidden);
    assert_eq!(view.notice(), None);
    // The app's own build knows which it is without asking the engine.
    let built = GpuSetting::new().view().switch != Switch::Hidden;
    assert_eq!(built, cfg!(feature = "gpu"));
}

#[test]
fn a_search_outranks_an_older_answer() {
    // The engine tries once more on its own after a lost device.
    let lost = || info(GpuState::Failed, GpuReason::DeviceLost);
    let trying = report(GpuState::Starting, GpuReason::None, false);
    assert_eq!(setting(lost(), Some(trying)).view(), enabled_row(DEVICE));
    let working = report(GpuState::Active, GpuReason::None, false);
    assert!(!setting(lost(), Some(working)).view().can_retry);
    // A search that never used the GPU says nothing against it.
    let off = report(GpuState::Off, GpuReason::None, true);
    assert_eq!(setting(ready(), Some(off)).view(), enabled_row(DEVICE));
}

#[test]
fn the_engine_is_asked_when_unknown_or_overtaken_by_a_search() {
    let lost = || info(GpuState::Failed, GpuReason::DeviceLost);
    let search = |state, reason| Some(report(state, reason, false));
    assert!(setting(initial_info(true), None).needs_info());
    assert!(!setting(ready(), None).needs_info());
    assert!(!setting(ready(), search(GpuState::Idle, GpuReason::LowGain)).needs_info());
    assert!(setting(lost(), search(GpuState::Active, GpuReason::None)).needs_info());
    assert!(setting(ready(), search(GpuState::Failed, GpuReason::DeviceLost)).needs_info());
    assert!(!setting(lost(), search(GpuState::Failed, GpuReason::DeviceLost)).needs_info());
    let mut off = setting(initial_info(true), None);
    off.set_enabled(false);
    assert!(!off.needs_info());
}

#[test]
fn trying_again_shows_the_help_text_until_the_engine_answers() {
    let lost = report(GpuState::Failed, GpuReason::TimedOut, true);
    let mut retried = setting(info(GpuState::Failed, GpuReason::TimedOut), Some(lost));
    retried.forget_failure();
    assert_eq!(retried.view(), enabled_row(HELP));
    retried.set_info(ready());
    assert_eq!(retried.view(), enabled_row(DEVICE));
}
