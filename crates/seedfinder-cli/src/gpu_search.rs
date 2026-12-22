//! GPU Stage-A preflight screening + parallel CPU verification driver for CLI.

use std::num::NonZeroUsize;
use std::time::Duration;
#[cfg(feature = "gpu")]
use std::time::Instant;

use shpd_seedfinder_core::challenges::Challenges;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::query::SearchQuery;
#[cfg(feature = "gpu")]
use shpd_seedfinder_core::search::FloorGate as _;
use shpd_seedfinder_core::search::{SearchProgress, WorldGenerator};
use shpd_seedfinder_core::seed::DungeonSeed;

use crate::gpu_config::{GpuMode, GpuOptions};

#[cfg(feature = "gpu")]
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader, U64LoHi};
#[cfg(feature = "gpu")]
use shpd_seedfinder_gpu::{GpuBackendPreference, GpuContext, GpuError, GpuPreflightPipeline};

#[cfg(feature = "gpu")]
use crate::gpu_config::{DEFAULT_DISCRETE_BATCH, DEFAULT_INTEGRATED_BATCH};
#[cfg(feature = "gpu")]
use crate::gpu_eval::VerifyContext;

/// Cumulative metrics returned by a GPU-screened search or benchmark run.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GpuRunStats {
    pub(crate) tested: u64,
    pub(crate) pruned: u64,
    pub(crate) matches: usize,
    pub(crate) elapsed: Duration,
}

impl GpuRunStats {
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn pruned_percent(&self) -> f64 {
        if self.tested == 0 {
            0.0
        } else {
            (self.pruned as f64 / self.tested as f64) * 100.0
        }
    }
}

/// Initialized GPU Stage-A preflight state ready to screen consecutive seed windows.
pub(crate) struct PreparedGpuPreflight {
    #[cfg(feature = "gpu")]
    ctx: GpuContext,
    #[cfg(feature = "gpu")]
    pipeline: GpuPreflightPipeline,
    #[cfg(feature = "gpu")]
    compiled: FlatPreflightQuery,
    #[cfg(feature = "gpu")]
    filter_summary: String,
    #[cfg(feature = "gpu")]
    batch_size: u32,
    #[cfg(feature = "gpu")]
    challenges: u32,
    #[cfg(feature = "gpu")]
    needs_vault: bool,
    #[cfg(not(feature = "gpu"))]
    never: std::convert::Infallible,
}

impl PreparedGpuPreflight {
    /// Compiles Stage-A preflight filters for `plan` and initializes the GPU
    /// backend according to `options` (honoring `SEEDFINDER_GPU*` env vars).
    pub(crate) fn prepare(
        plan: &QueryPlan,
        challenges: Challenges,
        options: GpuOptions,
    ) -> Result<Option<Self>, String> {
        let resolved = options.resolve()?;
        if resolved.mode == GpuMode::Off || plan.is_unsatisfiable() {
            return Ok(None);
        }
        #[cfg(not(feature = "gpu"))]
        {
            let _ = challenges;
            if resolved.mode.is_explicit_on() {
                return Err("this seed-seeker binary was compiled without GPU support \
                     (rebuild with default features or pass --no-gpu)"
                    .to_owned());
            }
            Ok(None)
        }
        #[cfg(feature = "gpu")]
        {
            let compiled = plan.compile_flat_preflight();
            let pref = resolved.mode.backend_preference();
            if !compiled.has_active_filters() {
                if resolved.mode.is_explicit_on() {
                    let ctx = GpuContext::new_with_backend(pref)
                        .map_err(|err| format_gpu_init_error(&err, pref))?;
                    eprintln!(
                        "GPU preflight: skipped on {} (query has no Stage-A filters: \
                         trinkets, early decks, feelings, quests, or vault-24); running on CPU",
                        ctx.info.short_label(),
                    );
                }
                return Ok(None);
            }
            let ctx = if resolved.mode.is_explicit_on() {
                GpuContext::new_with_backend(pref)
                    .map_err(|err| format_gpu_init_error(&err, pref))?
            } else {
                match GpuContext::try_new_with_backend(pref) {
                    Ok(Some(ctx)) => ctx,
                    Ok(None) => return Ok(None),
                    Err(err) => return Err(format_gpu_init_error(&err, pref)),
                }
            };
            let batch_size = resolved.batch_size.unwrap_or_else(|| {
                if ctx.info.is_discrete() {
                    DEFAULT_DISCRETE_BATCH
                } else {
                    DEFAULT_INTEGRATED_BATCH
                }
            });
            let pipeline = GpuPreflightPipeline::new(&ctx, &ctx.luts)
                .map_err(|err| format!("GPU preflight pipeline init failed: {err}"))?;
            Ok(Some(Self {
                pipeline,
                filter_summary: compiled.active_filter_labels().join(", "),
                ctx,
                compiled,
                batch_size,
                challenges: u32::from(challenges.bits()),
                needs_vault: plan.wants_vault_treasure(),
            }))
        }
    }

    pub(crate) fn summary_line(&self) -> String {
        #[cfg(feature = "gpu")]
        {
            format!(
                "{} · batch {} · filters: {}",
                self.ctx.info.short_label(),
                self.batch_size,
                self.filter_summary
            )
        }
        #[cfg(not(feature = "gpu"))]
        match self.never {}
    }

    /// Screens `total_seeds` starting from `start_seed` on the GPU and verifies
    /// every surviving seed with the exact CPU engine across `workers` threads.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub(crate) fn run_search<G, F>(
        &self,
        generator: &G,
        query: &SearchQuery,
        plan: &QueryPlan,
        workers: NonZeroUsize,
        start_seed: DungeonSeed,
        total_seeds: u64,
        max_results: usize,
        progress: &SearchProgress,
        mut on_match_batch: F,
    ) -> Result<GpuRunStats, String>
    where
        G: WorldGenerator,
        F: FnMut(&[DungeonSeed]) -> Result<(), String>,
    {
        #[cfg(not(feature = "gpu"))]
        {
            let _ = (
                generator,
                query,
                plan,
                workers,
                start_seed,
                total_seeds,
                max_results,
                progress,
                &mut on_match_batch,
            );
            match self.never {}
        }
        #[cfg(feature = "gpu")]
        {
            query.validate().map_err(|err| format!("{err:?}"))?;
            let started = Instant::now();
            let gen_depth = plan.generation_depth();
            let verify = VerifyContext {
                generator,
                query,
                plan,
                gen_depth,
                workers,
                progress,
            };
            let wave_size = workers.get().saturating_mul(16).clamp(16, 512);
            let (mut tested, mut pruned, mut matches) = (0_u64, 0_u64, 0_usize);
            for range in super::search_ranges(start_seed, total_seeds, u64::from(self.batch_size)) {
                if progress.is_cancelled() || matches >= max_results {
                    break;
                }
                let batch_len = range.end - range.start;
                #[allow(clippy::cast_possible_truncation)]
                let header = FlatSeedBatchHeader {
                    start_seed: U64LoHi::from_u64(range.start),
                    count: batch_len as u32,
                    max_depth: u32::from(gen_depth),
                    challenges: self.challenges,
                    flags: u32::from(self.needs_vault),
                    ..FlatSeedBatchHeader::default()
                };
                // Skip Pass 3 FlatRunState readback (4 B/survivor over PCIe/unified RAM).
                let mut survivors = self
                    .pipeline
                    .run_preflight_batch_with_options(&self.ctx, &header, &self.compiled, false)
                    .map_err(|err| format!("GPU preflight dispatch failed: {err}"))?
                    .survivors;
                if survivors.is_empty() {
                    tested += batch_len;
                    pruned += batch_len;
                    progress.record_tested(batch_len);
                    continue;
                }
                survivors.sort_unstable();
                let (mut eval_surv, mut stopped, mut last_off) = (0_u64, false, 0_u32);
                for wave in survivors.chunks(wave_size) {
                    if progress.is_cancelled() || matches >= max_results {
                        stopped = true;
                        break;
                    }
                    let (mut hits, done) = verify.eval_wave(range.start, wave);
                    hits.sort_unstable();
                    let rem = max_results.saturating_sub(matches);
                    let truncated = hits.len() > rem;
                    if truncated {
                        hits.truncate(rem);
                    }
                    if !hits.is_empty() {
                        matches += hits.len();
                        on_match_batch(&hits)?;
                    }
                    if truncated {
                        last_off = hits
                            .last()
                            .map_or(0, |s| u32::try_from(s.value() - range.start).unwrap_or(0));
                        eval_surv += wave.partition_point(|&o| o <= last_off) as u64;
                        stopped = true;
                        break;
                    }
                    if done > 0 {
                        eval_surv += done as u64;
                        last_off = wave[done - 1];
                    }
                    if progress.is_cancelled() || matches >= max_results {
                        stopped = true;
                        break;
                    }
                }
                if stopped {
                    if eval_surv > 0 {
                        let span = u64::from(last_off) + 1;
                        tested += span;
                        pruned += span.saturating_sub(eval_surv);
                        progress.record_tested(span);
                    }
                    break;
                }
                tested += batch_len;
                pruned += batch_len.saturating_sub(survivors.len() as u64);
                progress.record_tested(batch_len);
            }
            Ok(GpuRunStats {
                tested,
                pruned,
                matches,
                elapsed: started.elapsed(),
            })
        }
    }
}

#[cfg(feature = "gpu")]
fn format_gpu_init_error(err: &GpuError, pref: GpuBackendPreference) -> String {
    format!(
        "GPU backend '{}' unavailable: {err} (run `seed-seeker --gpu-info` to inspect adapters, or pass `--no-gpu`)",
        pref.as_str()
    )
}
