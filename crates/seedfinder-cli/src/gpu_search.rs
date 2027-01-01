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
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};
#[cfg(feature = "gpu")]
use shpd_seedfinder_gpu::{
    AutoRouteDecision, GpuBackendPreference, GpuContext, GpuError, GpuPreflightPipeline,
    GpuPreflightStream, PendingPreflightBatch, passes_measured_gain_gate, static_auto_route,
};

#[cfg(feature = "gpu")]
use crate::gpu_eval::VerifyContext;
#[cfg(feature = "gpu")]
use crate::gpu_screen::{WindowScreener, screen_windows};
#[cfg(feature = "gpu")]
use crate::gpu_window::BatchWindow;

/// The most seeds one dispatch holds on common GPUs. Larger batches are split
/// up and lose the overlap between GPU and CPU work.
#[cfg(feature = "gpu")]
const LARGE_BATCH: u32 = 4_194_240;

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
    /// The batch size a fast enough GPU moves to.
    #[cfg(feature = "gpu")]
    larger_batch: Option<u32>,
    #[cfg(feature = "gpu")]
    challenges: u32,
    #[cfg(feature = "gpu")]
    needs_vault: bool,
    /// Whether a GPU error ends the search instead of moving it to the CPU.
    #[cfg(feature = "gpu")]
    strict: bool,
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
        workers: NonZeroUsize,
    ) -> Result<Option<Self>, String> {
        let resolved = options.resolve()?;
        if resolved.mode == GpuMode::Off || plan.is_unsatisfiable() {
            return Ok(None);
        }
        #[cfg(not(feature = "gpu"))]
        {
            let _ = (challenges, workers);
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
                    let ctx = GpuContext::probe_with_backend(pref)
                        .map_err(|err| format_gpu_init_error(&err, pref))?;
                    crate::terminal::warn(format_args!(
                        "GPU preflight: skipped on {} (query has no Stage-A filters: \
                         trinkets, early decks, feelings, quests, or vault-24); running on CPU",
                        ctx.info.short_label(),
                    ));
                }
                return Ok(None);
            }
            let ctx = if resolved.mode.is_explicit_on() {
                GpuContext::probe_with_backend(pref)
                    .map_err(|err| format_gpu_init_error(&err, pref))?
            } else {
                match GpuContext::try_new_with_backend(pref) {
                    Ok(Some(ctx)) => ctx,
                    Ok(None) => return Ok(None),
                    Err(err) => {
                        let message = format_gpu_init_error(&err, pref);
                        return cpu_after_setup_error(&err, false, message).map(|()| None);
                    }
                }
            };
            let batch_size = resolved
                .batch_size
                .unwrap_or_else(|| ctx.info.recommended_stage_a_batch());
            let larger_batch = (resolved.batch_size.is_none()
                && (ctx.info.is_discrete() || ctx.info.is_integrated()))
            .then(|| GpuPreflightPipeline::max_chunk_seeds(&ctx).min(LARGE_BATCH));
            let strict = resolved.mode.is_explicit_on();
            if !strict
                && matches!(
                    static_auto_route(ctx.info.adapter_class(), &compiled, workers.get()),
                    AutoRouteDecision::SkipLowGain { .. }
                )
            {
                return Ok(None);
            }
            let pipeline = match compile_pipeline(&ctx, &compiled) {
                Ok(pipeline) => pipeline,
                Err(err) => {
                    let message = format!("GPU preflight pipeline init failed: {err}");
                    return cpu_after_setup_error(&err, strict, message).map(|()| None);
                }
            };
            Ok(Some(Self {
                pipeline,
                filter_summary: compiled.active_filter_labels().join(", "),
                ctx,
                compiled,
                batch_size,
                larger_batch,
                challenges: u32::from(challenges.bits()),
                needs_vault: plan.wants_vault_treasure(),
                strict,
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
    /// In auto mode a GPU failure moves the rest of the search to the CPU.
    #[allow(clippy::too_many_arguments)]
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
        on_match_batch: F,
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
                on_match_batch,
            );
            match self.never {}
        }
        #[cfg(feature = "gpu")]
        {
            query.validate().map_err(|err| format!("{err:?}"))?;
            let gen_depth = plan.generation_depth();
            let verify = VerifyContext {
                generator,
                query,
                plan,
                gen_depth,
                workers,
                progress,
            };
            let window = BatchWindow::new(self.batch_size, self.larger_batch);
            let adapter_class = self.ctx.info.adapter_class();
            let compiled = self.compiled;
            let worker_count = workers.get();
            screen_windows(
                StreamScreener {
                    window: &window,
                    prepared: self,
                    stream: self.pipeline.stream(&self.ctx),
                    gen_depth,
                },
                self.strict,
                move |screened, survivors| {
                    passes_measured_gain_gate(
                        adapter_class,
                        &compiled,
                        worker_count,
                        screened,
                        survivors,
                    )
                },
                &verify,
                super::search_ranges_sized(start_seed, total_seeds, || u64::from(window.seeds())),
                max_results,
                |message| crate::terminal::warn(format_args!("seed-seeker: {message}")),
                on_match_batch,
            )
        }
    }

    #[cfg(feature = "gpu")]
    #[allow(clippy::cast_possible_truncation)]
    fn batch_header(&self, range: &std::ops::Range<u64>, gen_depth: u8) -> FlatSeedBatchHeader {
        FlatSeedBatchHeader::new(
            range.start,
            (range.end - range.start) as u32,
            self.challenges,
            u32::from(gen_depth),
            self.needs_vault,
        )
    }
}

/// The pipelined GPU stream of one search.
#[cfg(feature = "gpu")]
struct StreamScreener<'a> {
    prepared: &'a PreparedGpuPreflight,
    stream: GpuPreflightStream<'a>,
    window: &'a BatchWindow,
    gen_depth: u8,
}

#[cfg(feature = "gpu")]
impl WindowScreener for StreamScreener<'_> {
    type Pending = PendingPreflightBatch;

    fn submit(&mut self, range: &std::ops::Range<u64>) -> Result<Self::Pending, GpuError> {
        let header = self.prepared.batch_header(range, self.gen_depth);
        self.stream.submit(&header, &self.prepared.compiled)
    }

    fn finish(&mut self, pending: Self::Pending) -> Result<Vec<u32>, GpuError> {
        let survivors = self.stream.finish(pending)?;
        self.window.finished(Instant::now());
        Ok(survivors)
    }
}

#[cfg(feature = "gpu")]
fn compile_pipeline(
    ctx: &GpuContext,
    compiled: &FlatPreflightQuery,
) -> Result<GpuPreflightPipeline, GpuError> {
    let pipeline = GpuPreflightPipeline::new(ctx, &ctx.luts)?;
    pipeline.warmup_for_query(ctx, compiled)?;
    Ok(pipeline)
}

/// Warns and lets the search run on the CPU, or returns `message` as the error
/// when the GPU was asked for by name or the backend setting itself is invalid.
#[cfg(feature = "gpu")]
fn cpu_after_setup_error(err: &GpuError, strict: bool, message: String) -> Result<(), String> {
    if strict || matches!(err, GpuError::InvalidBackend(_)) {
        return Err(message);
    }
    crate::terminal::warn(format_args!(
        "seed-seeker: GPU preflight unavailable ({err}); running on the CPU"
    ));
    Ok(())
}

#[cfg(feature = "gpu")]
fn format_gpu_init_error(err: &GpuError, pref: GpuBackendPreference) -> String {
    format!(
        "GPU backend '{}' unavailable: {err} (run `seed-seeker --gpu-info` to inspect adapters, or pass `--no-gpu`)",
        pref.as_str()
    )
}

#[cfg(all(test, feature = "gpu"))]
mod tests {
    use shpd_seedfinder_gpu::GpuError;

    use super::cpu_after_setup_error;

    #[test]
    fn setup_errors_fall_back_only_in_auto_mode() {
        for err in [
            GpuError::RequestDevice("driver".into()),
            GpuError::ShaderValidation("shader".into()),
            GpuError::DeviceLost("reset".into()),
            GpuError::Timeout("slow".into()),
        ] {
            assert_eq!(cpu_after_setup_error(&err, false, "m".into()), Ok(()));
            assert_eq!(
                cpu_after_setup_error(&err, true, "m".into()),
                Err("m".into())
            );
        }
        let invalid = GpuError::InvalidBackend("cuda".into());
        assert_eq!(
            cpu_after_setup_error(&invalid, false, "m".into()),
            Err("m".into())
        );
    }
}
