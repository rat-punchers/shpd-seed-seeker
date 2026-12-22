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
            pipeline
                .warmup_for_query(&ctx, &compiled)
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
            let mut ranges =
                super::search_ranges(start_seed, total_seeds, u64::from(self.batch_size));
            let mut stream = self.pipeline.stream(&self.ctx);
            let mut current = match ranges.next() {
                Some(first) if !progress.is_cancelled() && matches < max_results => {
                    let header = self.batch_header(&first, gen_depth);
                    let pending = stream
                        .submit(&header, &self.compiled)
                        .map_err(|err| format!("GPU preflight dispatch failed: {err}"))?;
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
                    let next_header = self.batch_header(&next_range, gen_depth);
                    let next_pending = stream
                        .submit(&next_header, &self.compiled)
                        .map_err(|err| format!("GPU preflight dispatch failed: {err}"))?;
                    current = Some((next_range, next_pending));
                }
                let batch_len = range.end - range.start;
                let survivors = stream
                    .finish(pending)
                    .map_err(|err| format!("GPU preflight readback failed: {err}"))?;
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
    }

    #[cfg(feature = "gpu")]
    #[allow(clippy::cast_possible_truncation)]
    fn batch_header(&self, range: &std::ops::Range<u64>, gen_depth: u8) -> FlatSeedBatchHeader {
        FlatSeedBatchHeader {
            start_seed: U64LoHi::from_u64(range.start),
            count: (range.end - range.start) as u32,
            max_depth: u32::from(gen_depth),
            challenges: self.challenges,
            flags: u32::from(self.needs_vault),
            ..FlatSeedBatchHeader::default()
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
