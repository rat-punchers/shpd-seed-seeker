//! Screens consecutive seed windows on the GPU, verifies the survivors on the
//! CPU, and moves the rest of the search to the CPU on low gain or GPU failure.

use std::ops::Range;
use std::time::Instant;

use shpd_seedfinder_core::search::WorldGenerator;
use shpd_seedfinder_core::seed::DungeonSeed;
use shpd_seedfinder_gpu::GpuError;

use crate::gpu_eval::VerifyContext;
use crate::gpu_search::GpuRunStats;

/// Minimum batch size before applying the measured 1-window auto gain gate.
const MIN_MEASURED_GAIN_WINDOW: u64 = 512;

/// Double-buffered window screening, as the GPU stream provides it.
pub(crate) trait WindowScreener {
    type Pending;
    /// Starts screening `range` without waiting for the result.
    fn submit(&mut self, range: &Range<u64>) -> Result<Self::Pending, GpuError>;
    /// Waits for a submitted window and returns its ascending survivor offsets.
    fn finish(&mut self, pending: Self::Pending) -> Result<Vec<u32>, GpuError>;
}

/// A screener that is dropped at its first error unless `strict`, or dropped
/// silently in auto mode when window 1 fails the measured selectivity gate.
struct FallibleScreener<S, W> {
    screener: Option<S>,
    strict: bool,
    warn: W,
}

impl<S: WindowScreener, W: FnMut(&str)> FallibleScreener<S, W> {
    const fn is_active(&self) -> bool {
        self.screener.is_some()
    }

    fn drop_low_gain(&mut self) {
        self.screener = None;
    }

    fn submit(&mut self, range: &Range<u64>) -> Result<Option<S::Pending>, String> {
        let Some(screener) = &mut self.screener else {
            return Ok(None);
        };
        match screener.submit(range) {
            Ok(pending) => Ok(Some(pending)),
            Err(err) => self.give_up("dispatch", &err).map(|()| None),
        }
    }

    fn finish(&mut self, pending: Option<S::Pending>) -> Result<Option<Vec<u32>>, String> {
        let (Some(screener), Some(pending)) = (&mut self.screener, pending) else {
            return Ok(None);
        };
        match screener.finish(pending) {
            Ok(survivors) => Ok(Some(survivors)),
            Err(err) => self.give_up("readback", &err).map(|()| None),
        }
    }

    fn give_up(&mut self, step: &str, err: &GpuError) -> Result<(), String> {
        if self.strict {
            return Err(format!("GPU preflight {step} failed: {err}"));
        }
        (self.warn)(&format!(
            "GPU preflight {step} failed ({err}); continuing on the CPU"
        ));
        self.screener = None;
        Ok(())
    }
}

/// Searches `ranges` in order, reporting matches in ascending order per range.
///
/// With `strict`, a GPU error ends the search and `gain_gate` is not enforced.
/// Otherwise `gain_gate` is checked once after the first window with at least
/// `512` seeds (handing off silently to CPU on low gain), and any GPU error
/// calls `warn` once before verifying every remaining window on the CPU.
#[allow(clippy::too_many_arguments)]
pub(crate) fn screen_windows<S, G, P, F>(
    screener: S,
    strict: bool,
    mut gain_gate: P,
    verify: &VerifyContext<'_, G>,
    mut ranges: impl Iterator<Item = Range<u64>>,
    max_results: usize,
    warn: impl FnMut(&str),
    mut on_match_batch: F,
) -> Result<GpuRunStats, String>
where
    S: WindowScreener,
    G: WorldGenerator,
    P: FnMut(u64, usize) -> bool,
    F: FnMut(&[DungeonSeed]) -> Result<(), String>,
{
    let started = Instant::now();
    let progress = verify.progress;
    let unbounded = max_results == usize::MAX;
    let surv_wave = if unbounded {
        verify.workers.get().saturating_mul(64).clamp(64, 2_048)
    } else {
        verify.workers.get().saturating_mul(16).clamp(16, 512)
    };
    let cpu_wave = if unbounded {
        UNBOUNDED_CPU_WAVE_SEEDS
    } else {
        CPU_WAVE_SEEDS
    };
    let mut gpu = FallibleScreener {
        screener: Some(screener),
        strict,
        warn,
    };
    let mut gain_checked = false;
    let (mut tested, mut pruned, mut matches) = (0_u64, 0_u64, 0_usize);
    let mut current = match ranges.next() {
        Some(first) if !progress.is_cancelled() && matches < max_results => {
            let pending = gpu.submit(&first)?;
            Some((first, pending))
        }
        _ => None,
    };
    verify.with_pool(|pool| {
        while let Some((range, pending)) = current.take() {
            if progress.is_cancelled() || matches >= max_results {
                break;
            }
            let batch_len = range.end - range.start;
            let check_gain_now = !gpu.strict
                && !gain_checked
                && gpu.is_active()
                && batch_len >= MIN_MEASURED_GAIN_WINDOW;
            if !check_gain_now && let Some(next_range) = ranges.next() {
                let next_pending = gpu.submit(&next_range)?;
                current = Some((next_range, next_pending));
            }
            let finished = gpu.finish(pending)?;
            if check_gain_now {
                if let Some(survivors) = &finished {
                    gain_checked = true;
                    if !gain_gate(batch_len, survivors.len()) {
                        gpu.drop_low_gain();
                    }
                }
                if let Some(next_range) = ranges.next() {
                    let next_pending = gpu.submit(&next_range)?;
                    current = Some((next_range, next_pending));
                }
            }
            let out = match finished {
                Some(survivors) if survivors.is_empty() => {
                    tested += batch_len;
                    pruned += batch_len;
                    progress.record_tested(batch_len);
                    continue;
                }
                Some(survivors) => pool.verify_batch(
                    range.start,
                    batch_len,
                    survivors,
                    surv_wave,
                    max_results,
                    &mut matches,
                    &mut on_match_batch,
                )?,
                None => pool.verify_unscreened_range(
                    range.start,
                    batch_len,
                    cpu_wave,
                    max_results,
                    &mut matches,
                    &mut on_match_batch,
                )?,
            };
            tested += out.tested;
            pruned += out.pruned;
            if out.tested > 0 {
                progress.record_tested(out.tested);
            }
            if out.stopped {
                break;
            }
        }
        Ok(GpuRunStats {
            tested,
            pruned,
            matches,
            elapsed: started.elapsed(),
        })
    })
}

/// Seeds verified per wave of an unscreened window when results are capped.
#[allow(clippy::cast_possible_truncation)]
const CPU_WAVE_SEEDS: usize = crate::SEARCH_WINDOW_SEEDS as usize;
const UNBOUNDED_CPU_WAVE_SEEDS: usize = 65_536;

#[cfg(test)]
#[path = "gpu_screen_tests.rs"]
mod tests;
