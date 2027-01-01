//! Parallel CPU verification of GPU Stage-A survivor offsets and unscreened
//! CPU fallback ranges.

#[path = "gpu_eval_pool.rs"]
mod pool;

use std::num::NonZeroUsize;
use std::sync::Arc;

use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::search::{SearchProgress, WorldGenerator};
use shpd_seedfinder_core::seed::DungeonSeed;

use self::pool::PoolJob;
pub(crate) use self::pool::VerifyPool;

/// Shared read-only context for verifying GPU survivor offsets on CPU workers.
pub(crate) struct VerifyContext<'a, G: WorldGenerator> {
    pub(crate) generator: &'a G,
    pub(crate) query: &'a SearchQuery,
    pub(crate) plan: &'a QueryPlan,
    pub(crate) gen_depth: u8,
    pub(crate) workers: NonZeroUsize,
    pub(crate) progress: &'a SearchProgress,
}

/// Outcome of verifying a single GPU preflight batch on CPU workers.
pub(crate) struct BatchVerifyOutcome {
    pub(crate) tested: u64,
    pub(crate) pruned: u64,
    pub(crate) stopped: bool,
}

fn emit_wave_hits<F>(
    hits: &mut Vec<DungeonSeed>,
    max_results: usize,
    matches: &mut usize,
    on_match_batch: &mut F,
) -> Result<bool, String>
where
    F: FnMut(&[DungeonSeed]) -> Result<(), String>,
{
    hits.sort_unstable();
    let rem = max_results.saturating_sub(*matches);
    let truncated = hits.len() > rem;
    if truncated {
        hits.truncate(rem);
    }
    if !hits.is_empty() {
        *matches += hits.len();
        on_match_batch(hits)?;
    }
    Ok(truncated)
}

impl<G: WorldGenerator> VerifyPool<'_, '_, G> {
    /// Verifies ascending `survivors` in parallel waves, emitting matches via
    /// `on_match_batch` and honoring cancellation and `max_results`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn verify_batch<F>(
        &self,
        base_seed: u64,
        batch_len: u64,
        survivors: Vec<u32>,
        wave_size: usize,
        max_results: usize,
        matches: &mut usize,
        on_match_batch: &mut F,
    ) -> Result<BatchVerifyOutcome, String>
    where
        F: FnMut(&[DungeonSeed]) -> Result<(), String>,
    {
        let total_surv = survivors.len();
        let survivors = Arc::new(survivors);
        let (mut eval_surv, mut stopped, mut last_off) = (0_u64, false, 0_u32);
        let mut wave_start = 0;
        while wave_start < total_surv {
            if self.ctx.progress.is_cancelled() || *matches >= max_results {
                stopped = true;
                break;
            }
            let wave_end = (wave_start + wave_size).min(total_surv);
            let wave_len = wave_end - wave_start;
            let chunk =
                (wave_len / (self.ctx.workers.get() * 4)).clamp(super::SEARCH_CHUNK_SIZE, 32);
            let (mut hits, done) = self.dispatch(
                &PoolJob::Survivors {
                    base_seed,
                    survivors: Arc::clone(&survivors),
                    wave_start,
                    wave_end,
                    chunk,
                },
                wave_len,
            );
            let truncated = emit_wave_hits(&mut hits, max_results, matches, on_match_batch)?;
            let wave = &survivors[wave_start..wave_end];
            if truncated {
                last_off = hits
                    .last()
                    .map_or(0, |s| u32::try_from(s.value() - base_seed).unwrap_or(0));
                eval_surv += wave.partition_point(|&o| o <= last_off) as u64;
                stopped = true;
                break;
            }
            if done > 0 {
                eval_surv += done as u64;
                last_off = wave[done - 1];
            }
            if self.ctx.progress.is_cancelled() || *matches >= max_results {
                stopped = true;
                break;
            }
            wave_start = wave_end;
        }
        if stopped {
            let tested = if eval_surv > 0 {
                u64::from(last_off) + 1
            } else {
                0
            };
            return Ok(BatchVerifyOutcome {
                tested,
                pruned: tested.saturating_sub(eval_surv),
                stopped: true,
            });
        }
        Ok(BatchVerifyOutcome {
            tested: batch_len,
            pruned: batch_len.saturating_sub(total_surv as u64),
            stopped: false,
        })
    }

    /// Verifies a contiguous unscreened CPU range via `for_each_gated` with zero
    /// survivor-offset vector allocation.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn verify_unscreened_range<F>(
        &self,
        base_seed: u64,
        batch_len: u64,
        wave_size: usize,
        max_results: usize,
        matches: &mut usize,
        on_match_batch: &mut F,
    ) -> Result<BatchVerifyOutcome, String>
    where
        F: FnMut(&[DungeonSeed]) -> Result<(), String>,
    {
        let mut offset = 0_u64;
        while offset < batch_len {
            if self.ctx.progress.is_cancelled() || *matches >= max_results {
                return Ok(BatchVerifyOutcome {
                    tested: offset,
                    pruned: 0,
                    stopped: true,
                });
            }
            let len = wave_size.min(usize::try_from(batch_len - offset).unwrap_or(wave_size));
            let chunk = (len / (self.ctx.workers.get() * 4)).clamp(super::SEARCH_CHUNK_SIZE, 256);
            let (mut hits, done) = self.dispatch(
                &PoolJob::Range {
                    base_seed: base_seed + offset,
                    len,
                    chunk,
                },
                len,
            );
            if emit_wave_hits(&mut hits, max_results, matches, on_match_batch)? {
                let last_off = hits.last().map_or(0, |s| s.value() - base_seed);
                return Ok(BatchVerifyOutcome {
                    tested: last_off + 1,
                    pruned: 0,
                    stopped: true,
                });
            }
            offset += done as u64;
            if self.ctx.progress.is_cancelled() || *matches >= max_results {
                return Ok(BatchVerifyOutcome {
                    tested: offset,
                    pruned: 0,
                    stopped: true,
                });
            }
        }
        Ok(BatchVerifyOutcome {
            tested: batch_len,
            pruned: 0,
            stopped: false,
        })
    }
}
