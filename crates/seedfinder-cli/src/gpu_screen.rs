//! Screens consecutive seed windows on the GPU, verifies the survivors on the
//! CPU, and moves the rest of the search to the CPU if the GPU fails.

use std::ops::Range;
use std::time::Instant;

use shpd_seedfinder_core::search::WorldGenerator;
use shpd_seedfinder_core::seed::DungeonSeed;
use shpd_seedfinder_gpu::GpuError;

use crate::gpu_eval::VerifyContext;
use crate::gpu_search::GpuRunStats;

/// Double-buffered window screening, as the GPU stream provides it.
pub(crate) trait WindowScreener {
    type Pending;
    /// Starts screening `range` without waiting for the result.
    fn submit(&mut self, range: &Range<u64>) -> Result<Self::Pending, GpuError>;
    /// Waits for a submitted window and returns its ascending survivor offsets.
    fn finish(&mut self, pending: Self::Pending) -> Result<Vec<u32>, GpuError>;
}

/// A screener that is dropped at its first error unless `strict`. Windows
/// without a screening result are verified in full on the CPU.
struct FallibleScreener<S, W> {
    screener: Option<S>,
    strict: bool,
    warn: W,
}

impl<S: WindowScreener, W: FnMut(&str)> FallibleScreener<S, W> {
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
/// With `strict`, a GPU error ends the search. Otherwise `warn` is called once
/// and every window not yet finished, in flight or not, is verified on the CPU.
pub(crate) fn screen_windows<S, G, F>(
    screener: S,
    strict: bool,
    verify: &VerifyContext<'_, G>,
    mut ranges: impl Iterator<Item = Range<u64>>,
    max_results: usize,
    warn: impl FnMut(&str),
    mut on_match_batch: F,
) -> Result<GpuRunStats, String>
where
    S: WindowScreener,
    G: WorldGenerator,
    F: FnMut(&[DungeonSeed]) -> Result<(), String>,
{
    let started = Instant::now();
    let progress = verify.progress;
    let wave_size = verify.workers.get().saturating_mul(16).clamp(16, 512);
    let mut gpu = FallibleScreener {
        screener: Some(screener),
        strict,
        warn,
    };
    let (mut tested, mut pruned, mut matches) = (0_u64, 0_u64, 0_usize);
    let mut current = match ranges.next() {
        Some(first) if !progress.is_cancelled() && matches < max_results => {
            let pending = gpu.submit(&first)?;
            Some((first, pending))
        }
        _ => None,
    };
    while let Some((range, pending)) = current.take() {
        if progress.is_cancelled() || matches >= max_results {
            break;
        }
        // Prefetch the next batch into the alternate GPU slot before
        // waiting on or CPU-verifying the current batch.
        if let Some(next_range) = ranges.next() {
            let next_pending = gpu.submit(&next_range)?;
            current = Some((next_range, next_pending));
        }
        let batch_len = range.end - range.start;
        let (survivors, wave_size) = match gpu.finish(pending)? {
            Some(survivors) => (survivors, wave_size),
            None => (all_offsets(batch_len), CPU_WAVE_SEEDS),
        };
        if survivors.is_empty() {
            tested += batch_len;
            pruned += batch_len;
            progress.record_tested(batch_len);
            continue;
        }
        let out = verify.verify_batch(
            range.start,
            batch_len,
            &survivors,
            wave_size,
            max_results,
            &mut matches,
            &mut on_match_batch,
        )?;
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
}

/// Seeds verified per wave of an unscreened window, as in the plain CPU search.
#[allow(clippy::cast_possible_truncation)]
const CPU_WAVE_SEEDS: usize = crate::SEARCH_WINDOW_SEEDS as usize;

fn all_offsets(len: u64) -> Vec<u32> {
    (0..u32::try_from(len).expect("a GPU window fits u32")).collect()
}

#[cfg(test)]
#[path = "gpu_screen_tests.rs"]
mod tests;
