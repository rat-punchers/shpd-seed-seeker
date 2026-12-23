//! Parallel CPU verification of GPU Stage-A survivor offsets.

use std::num::NonZeroUsize;
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::search::{SearchProgress, WorldGenerator};
use shpd_seedfinder_core::seed::DungeonSeed;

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

impl<G: WorldGenerator> VerifyContext<'_, G> {
    /// Verifies ascending `survivors` in parallel waves, emitting matches via
    /// `on_match_batch` and honoring cancellation and `max_results`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn verify_batch<F>(
        &self,
        base_seed: u64,
        batch_len: u64,
        survivors: &[u32],
        wave_size: usize,
        max_results: usize,
        matches: &mut usize,
        on_match_batch: &mut F,
    ) -> Result<BatchVerifyOutcome, String>
    where
        F: FnMut(&[DungeonSeed]) -> Result<(), String>,
    {
        let (mut eval_surv, mut stopped, mut last_off) = (0_u64, false, 0_u32);
        for wave in survivors.chunks(wave_size) {
            if self.progress.is_cancelled() || *matches >= max_results {
                stopped = true;
                break;
            }
            let (mut hits, done) = self.eval_wave(base_seed, wave);
            hits.sort_unstable();
            let rem = max_results.saturating_sub(*matches);
            let truncated = hits.len() > rem;
            if truncated {
                hits.truncate(rem);
            }
            if !hits.is_empty() {
                *matches += hits.len();
                on_match_batch(&hits)?;
            }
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
            if self.progress.is_cancelled() || *matches >= max_results {
                stopped = true;
                break;
            }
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
            pruned: batch_len.saturating_sub(survivors.len() as u64),
            stopped: false,
        })
    }

    /// Verifies one sorted wave of survivor offsets across up to `workers` CPU
    /// threads, returning `(matches, offsets_evaluated)`.
    pub(crate) fn eval_wave(&self, base_seed: u64, offsets: &[u32]) -> (Vec<DungeonSeed>, usize) {
        let chunk = super::SEARCH_CHUNK_SIZE;
        let threads = self.workers.get().min(offsets.len().div_ceil(chunk));
        if threads <= 1 {
            let (mut hits, mut done) = (Vec::new(), 0);
            for slice in offsets.chunks(chunk) {
                if self.progress.is_cancelled() {
                    break;
                }
                self.eval_slice(base_seed, slice, &mut hits);
                done += slice.len();
            }
            return (hits, done);
        }

        let cursor = AtomicUsize::new(0);
        let collected = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    let mut local = Vec::new();
                    while !self.progress.is_cancelled() {
                        let start = cursor.fetch_add(chunk, Ordering::Relaxed);
                        if start >= offsets.len() {
                            break;
                        }
                        let end = (start + chunk).min(offsets.len());
                        self.eval_slice(base_seed, &offsets[start..end], &mut local);
                    }
                    if !local.is_empty() {
                        collected
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .extend(local);
                    }
                });
            }
        });
        let done = cursor.load(Ordering::Relaxed).min(offsets.len());
        let hits = collected
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (hits, done)
    }

    fn eval_slice(&self, base_seed: u64, offsets: &[u32], out: &mut Vec<DungeonSeed>) {
        let seeds: Vec<DungeonSeed> = offsets
            .iter()
            .map(|&off| DungeonSeed::new(base_seed + u64::from(off)).expect("valid survivor seed"))
            .collect();
        for world in self
            .generator
            .generate_batch_gated(&seeds, self.gen_depth, self.plan)
            .into_iter()
            .flatten()
        {
            if self.query.matches(&world) {
                out.push(world.seed);
            }
        }
    }
}
