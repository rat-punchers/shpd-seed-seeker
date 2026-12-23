//! Async WebGPU staging buffer `map_async` readback with JS timer timeout
//! and > 4,095-survivor on-demand tail copy.

use core::mem::size_of;

use bytemuck::Pod;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};

use crate::device::GpuError;
use crate::device_wasm::{WebGpuContext, WebGpuError, WebGpuHealth};
use crate::wasm_async::{JsTimerGuard, oneshot};

use super::super::buffers::PreflightScratch;
use super::super::plan::OutputSlot;
use super::super::readback::{FAST_INLINE_SURVIVORS, FAST_INLINE_WORDS};
use super::super::{GpuPreflightPipeline, PACKED_INDEX_MASK};

pub(super) fn map_gpu_error(health: &WebGpuHealth, err: &GpuError) -> WebGpuError {
    if let Err(lost) = health.check() {
        return lost;
    }
    match err {
        GpuError::ShaderValidation(m)
        | GpuError::RequestDevice(m)
        | GpuError::InvalidBackend(m) => WebGpuError::InitFailed(m.clone()),
        GpuError::NoAdapter => WebGpuError::NoAdapter,
        GpuError::SoftwareOnly => WebGpuError::SoftwareOnly,
        GpuError::BufferReadback(m) | GpuError::DeviceLost(m) => WebGpuError::DeviceLost(m.clone()),
        GpuError::Timeout(m) => WebGpuError::TimedOut(m.clone()),
    }
}

#[allow(clippy::cast_possible_truncation)]
fn remaining_ms(deadline_ms: f64) -> Result<i32, WebGpuError> {
    let rem = deadline_ms - js_sys::Date::now();
    if rem <= 0.0 {
        return Err(WebGpuError::TimedOut(
            "Stage-A WebGPU batch timed out".into(),
        ));
    }
    Ok(rem.ceil().clamp(1.0, f64::from(i32::MAX)) as i32)
}

pub(super) async fn run_chunk_on_scratch(
    web: &WebGpuContext,
    pipeline: &GpuPreflightPipeline,
    scratch: &mut PreflightScratch,
    header: &FlatSeedBatchHeader,
    query: &FlatPreflightQuery,
    timeout_ms: i32,
) -> Result<Vec<u32>, WebGpuError> {
    let deadline = js_sys::Date::now() + f64::from(timeout_ms.max(1));
    let count = header.count;
    let (final_slot, _) = pipeline
        .encode_and_submit_chunk(&web.ctx, scratch, header, query, false)
        .map_err(|err| map_gpu_error(&web.health, &err))?;

    let inline_words = (count as usize).saturating_add(1).min(FAST_INLINE_WORDS);
    let (n, mut out) = map_staging_async(
        &scratch.survivors_staging,
        inline_words,
        remaining_ms(deadline)?,
        &web.health,
        |words: &[u32]| {
            let n = (words[0] as usize).min(count as usize);
            if n == 0 {
                return (0, Vec::new());
            }
            let head = n.min(FAST_INLINE_SURVIVORS);
            let mut buf = Vec::with_capacity(n);
            buf.extend(words[1..=head].iter().map(|&w| w & PACKED_INDEX_MASK));
            (n, buf)
        },
    )
    .await?;

    if n > FAST_INLINE_SURVIVORS {
        read_tail_survivors(web, scratch, final_slot, n, deadline, &mut out).await?;
    }
    web.health.check()?;
    Ok(out)
}

async fn read_tail_survivors(
    web: &WebGpuContext,
    scratch: &mut PreflightScratch,
    final_slot: OutputSlot,
    total_survivors: usize,
    deadline: f64,
    out: &mut Vec<u32>,
) -> Result<(), WebGpuError> {
    let tail_words = total_survivors - FAST_INLINE_SURVIVORS;
    scratch.ensure_staging(&web.ctx.device, tail_words);
    let final_out = scratch
        .final_output(final_slot)
        .map_err(|err| map_gpu_error(&web.health, &err))?;
    let mut enc = web
        .ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("shpd-stage-a-tail-readback"),
        });
    enc.copy_buffer_to_buffer(
        final_out,
        (FAST_INLINE_WORDS as u64) * 4,
        &scratch.survivors_staging,
        0,
        (tail_words as u64) * 4,
    );
    web.ctx.queue.submit(Some(enc.finish()));
    map_staging_async(
        &scratch.survivors_staging,
        tail_words,
        remaining_ms(deadline)?,
        &web.health,
        |words: &[u32]| {
            out.extend(words.iter().map(|&w| w & PACKED_INDEX_MASK));
        },
    )
    .await
}

async fn map_staging_async<T: Pod, R, F>(
    staging: &wgpu::Buffer,
    count: usize,
    timeout_ms: i32,
    health: &WebGpuHealth,
    f: F,
) -> Result<R, WebGpuError>
where
    F: FnOnce(&[T]) -> R,
{
    let byte_len = count
        .checked_mul(size_of::<T>())
        .ok_or_else(|| WebGpuError::DeviceLost("staging readback byte overflow".into()))?;
    let copy_len = u64::try_from(byte_len)
        .map_err(|_| WebGpuError::DeviceLost("staging readback byte len exceeds u64".into()))?;
    let slice = staging.slice(0..copy_len);
    let (tx, rx) = oneshot::<Result<(), WebGpuError>>();
    let tx_map = tx.clone();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        tx_map.send(res.map_err(|err| WebGpuError::DeviceLost(format!("map_async failed: {err}"))));
    });
    let _timer = JsTimerGuard::start(timeout_ms, move || {
        tx.send(Err(WebGpuError::TimedOut(format!(
            "WebGPU buffer map_async timed out after {timeout_ms} ms"
        ))));
    });
    let map_res = rx.await;
    if let Err(err) = map_res {
        health.check()?;
        return Err(err);
    }
    let out = match slice.get_mapped_range() {
        Ok(view) => Ok(f(bytemuck::cast_slice::<u8, T>(&view))),
        Err(err) => Err(WebGpuError::DeviceLost(format!(
            "get_mapped_range failed: {err}"
        ))),
    };
    staging.unmap();
    out
}
