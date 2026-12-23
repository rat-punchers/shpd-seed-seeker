//! Browser WebGPU (`wasm32`) context initialization and JS adapter info probe.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use js_sys::{Function, Object, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

use crate::buffers::GpuLutBuffers;
use crate::device::{GpuContext, build_device_info};
use crate::device_fault::DeviceFaultState;
use crate::wasm_async::with_timeout;
pub use crate::wasm_async::{
    BATCH_TIMEOUT_MS, SETUP_TIMEOUT_MS, WebGpuError, WebGpuErrorScopes, WebGpuHealth,
};

/// Live browser WebGPU context plus raw JS adapter metadata and health tracker.
pub struct WebGpuContext {
    pub ctx: GpuContext,
    pub health: WebGpuHealth,
    pub raw_description: String,
    pub raw_vendor: String,
}

/// Reads a string property; empty when `obj` is no object or lacks it.
fn js_prop_string(obj: &JsValue, key: &str) -> String {
    Reflect::get(obj, &JsValue::from_str(key))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default()
}

/// Reads a boolean property; `false` when `obj` is no object or lacks it.
fn js_prop_bool(obj: &JsValue, key: &str) -> bool {
    Reflect::get(obj, &JsValue::from_str(key))
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

async fn probe_js_adapter_info() -> Result<(String, String), WebGpuError> {
    let global = js_sys::global();
    let nav = Reflect::get(&global, &JsValue::from_str("navigator"))
        .map_err(|_| WebGpuError::NoAdapter)?;
    if nav.is_null() || nav.is_undefined() {
        return Err(WebGpuError::NoAdapter);
    }
    let gpu = Reflect::get(&nav, &JsValue::from_str("gpu")).map_err(|_| WebGpuError::NoAdapter)?;
    if gpu.is_null() || gpu.is_undefined() {
        return Err(WebGpuError::NoAdapter);
    }
    let req_fn = Reflect::get(&gpu, &JsValue::from_str("requestAdapter"))
        .ok()
        .and_then(|v| v.dyn_into::<Function>().ok())
        .ok_or(WebGpuError::NoAdapter)?;
    let opts = Object::new();
    let _ = Reflect::set(
        &opts,
        &JsValue::from_str("powerPreference"),
        &JsValue::from_str("high-performance"),
    );
    let promise: Promise = req_fn
        .call1(&gpu, &opts)
        .map_err(|_| WebGpuError::NoAdapter)?
        .dyn_into()
        .map_err(|_| WebGpuError::NoAdapter)?;
    let adapter = with_timeout(SETUP_TIMEOUT_MS, "adapter probe", JsFuture::from(promise))
        .await?
        .map_err(|_| WebGpuError::NoAdapter)?;
    if adapter.is_null() || adapter.is_undefined() {
        return Err(WebGpuError::NoAdapter);
    }
    let info = Reflect::get(&adapter, &JsValue::from_str("info")).unwrap_or(JsValue::UNDEFINED);
    if js_prop_bool(&adapter, "isFallbackAdapter") || js_prop_bool(&info, "isFallbackAdapter") {
        return Err(WebGpuError::SoftwareOnly);
    }
    Ok((
        js_prop_string(&info, "description"),
        js_prop_string(&info, "vendor"),
    ))
}

fn install_health_callbacks(device: &wgpu::Device, health: &WebGpuHealth) {
    let lost = Arc::clone(&health.lost);
    let destroying = Arc::clone(&health.destroying);
    device.set_device_lost_callback(move |reason, message| {
        if reason == wgpu::DeviceLostReason::Destroyed && destroying.load(Ordering::SeqCst) {
            return;
        }
        if let Ok(mut guard) = lost.lock()
            && guard.is_none()
        {
            *guard = Some(format!("{reason:?}: {message}"));
        }
    });

    let uncaptured = Arc::clone(&health.uncaptured);
    device.on_uncaptured_error(Arc::new(move |err| {
        if let Ok(mut guard) = uncaptured.lock()
            && guard.is_none()
        {
            *guard = Some(err.to_string());
        }
    }));
}

/// Initializes a browser WebGPU [`WebGpuContext`] using `BROWSER_WEBGPU`.
///
/// # Errors
/// Returns [`WebGpuError`] (`NoAdapter`, `SoftwareOnly`, `InitFailed`,
/// `DeviceLost`, or `TimedOut`).
pub async fn create_webgpu_context() -> Result<WebGpuContext, WebGpuError> {
    let (js_desc, raw_vendor) = probe_js_adapter_info().await?;

    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::BROWSER_WEBGPU;
    let instance = wgpu::Instance::new(desc);

    let adapter = with_timeout(
        SETUP_TIMEOUT_MS,
        "WebGPU request_adapter",
        instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..wgpu::RequestAdapterOptions::default()
        }),
    )
    .await?
    .map_err(|_| WebGpuError::NoAdapter)?;

    let adapter_info = adapter.get_info();
    if adapter_info.device_type == wgpu::DeviceType::Cpu {
        return Err(WebGpuError::SoftwareOnly);
    }

    let mut limits = adapter.limits();
    limits.min_uniform_buffer_offset_alignment =
        limits.min_uniform_buffer_offset_alignment.max(256);
    limits.min_storage_buffer_offset_alignment =
        limits.min_storage_buffer_offset_alignment.max(256);

    let (device, queue) = with_timeout(
        SETUP_TIMEOUT_MS,
        "WebGPU request_device",
        adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("shpd-seedfinder-webgpu"),
            required_features: wgpu::Features::empty(),
            required_limits: limits,
            default_queue: wgpu::QueueDescriptor {
                label: Some("shpd-seedfinder-webgpu-queue"),
            },
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }),
    )
    .await?
    .map_err(|err| WebGpuError::InitFailed(err.to_string()))?;

    let health = WebGpuHealth::default();
    install_health_callbacks(&device, &health);

    let scopes = WebGpuErrorScopes::push(&device);
    let luts = GpuLutBuffers::new(&device);
    scopes
        .finish(&health, SETUP_TIMEOUT_MS, "LUT upload")
        .await?;

    let raw_description = if js_desc.trim().is_empty() {
        adapter_info.name.clone()
    } else {
        js_desc
    };
    let info = build_device_info(&adapter_info, &device.limits());

    Ok(WebGpuContext {
        ctx: GpuContext {
            device,
            queue,
            info,
            luts,
            fault: Arc::new(DeviceFaultState::default()),
        },
        health,
        raw_description,
        raw_vendor,
    })
}
