//! `wasm32` async primitives: non-panicking WebGPU error/health tracking,
//! single-threaded oneshot channels, and RAII JS `setTimeout` guards.

use core::fmt;
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use js_sys::{Function, Reflect};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};

/// Setup timeout budget (30 s, per spec Section 6.6).
pub const SETUP_TIMEOUT_MS: i32 = 30_000;
/// Per-batch readback timeout budget (5 s, per spec Sections 6.6 & 6.7).
pub const BATCH_TIMEOUT_MS: i32 = 5_000;

/// Browser WebGPU failure variants mapping cleanly to Section 6.4 reason codes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WebGpuError {
    NoAdapter,
    SoftwareOnly,
    InitFailed(String),
    DeviceLost(String),
    TimedOut(String),
}

impl WebGpuError {
    /// Section 6.4 wire reason string for `gpu_info` and JS rejections.
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        match self {
            Self::NoAdapter => "noAdapter",
            Self::SoftwareOnly => "softwareOnly",
            Self::InitFailed(_) => "initFailed",
            Self::DeviceLost(_) => "deviceLost",
            Self::TimedOut(_) => "timedOut",
        }
    }
}

impl fmt::Display for WebGpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter => write!(f, "no WebGPU adapter available"),
            Self::SoftwareOnly => write!(f, "only a software/fallback WebGPU adapter is available"),
            Self::InitFailed(m) => write!(f, "WebGPU init failed: {m}"),
            Self::DeviceLost(m) => write!(f, "WebGPU device lost or error: {m}"),
            Self::TimedOut(m) => write!(f, "WebGPU timed out: {m}"),
        }
    }
}

impl std::error::Error for WebGpuError {}

/// Shared non-panicking device-loss and uncaptured-error tracker.
#[derive(Clone, Debug, Default)]
pub struct WebGpuHealth {
    pub(crate) lost: Arc<Mutex<Option<String>>>,
    pub(crate) uncaptured: Arc<Mutex<Option<String>>>,
    pub(crate) destroying: Arc<AtomicBool>,
}

impl WebGpuHealth {
    /// Marks intentional shutdown so `DeviceLostReason::Destroyed` is ignored.
    pub fn mark_destroying(&self) {
        self.destroying.store(true, Ordering::SeqCst);
    }

    /// Returns `Err(WebGpuError::DeviceLost)` if the device was lost or raised
    /// an uncaptured WebGPU error.
    ///
    /// # Errors
    /// Returns [`WebGpuError::DeviceLost`] when a loss or error was recorded.
    pub fn check(&self) -> Result<(), WebGpuError> {
        if let Ok(guard) = self.lost.lock()
            && let Some(msg) = guard.as_ref()
        {
            return Err(WebGpuError::DeviceLost(msg.clone()));
        }
        if let Ok(guard) = self.uncaptured.lock()
            && let Some(msg) = guard.as_ref()
        {
            return Err(WebGpuError::DeviceLost(msg.clone()));
        }
        Ok(())
    }
}

/// Captures WebGPU validation, OOM, and internal errors across a setup step.
pub struct WebGpuErrorScopes {
    val: wgpu::ErrorScopeGuard,
    oom: wgpu::ErrorScopeGuard,
    int: wgpu::ErrorScopeGuard,
}

impl WebGpuErrorScopes {
    /// Pushes Validation, `OutOfMemory`, and Internal error scopes on `device`.
    #[must_use]
    pub fn push(device: &wgpu::Device) -> Self {
        Self {
            val: device.push_error_scope(wgpu::ErrorFilter::Validation),
            oom: device.push_error_scope(wgpu::ErrorFilter::OutOfMemory),
            int: device.push_error_scope(wgpu::ErrorFilter::Internal),
        }
    }

    /// Pops all three scopes with a timeout, turning any captured error into
    /// [`WebGpuError::InitFailed`] (or [`WebGpuError::DeviceLost`] if lost).
    ///
    /// # Errors
    /// Returns [`WebGpuError`] if a scope captured an error, lost the device,
    /// or timed out.
    pub async fn finish(
        self,
        health: &WebGpuHealth,
        timeout_ms: i32,
        label: &str,
    ) -> Result<(), WebGpuError> {
        let int_err = with_timeout(timeout_ms, label, self.int.pop()).await?;
        let oom_err = with_timeout(timeout_ms, label, self.oom.pop()).await?;
        let val_err = with_timeout(timeout_ms, label, self.val.pop()).await?;
        health.check()?;
        if let Some(err) = val_err.or(oom_err).or(int_err) {
            return Err(WebGpuError::InitFailed(format!("{label}: {err}")));
        }
        Ok(())
    }
}

struct OneshotState<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

/// Single-threaded `wasm32` oneshot sender (clonable so timer + callback race).
pub(crate) struct OneshotSender<T>(Rc<RefCell<OneshotState<T>>>);

impl<T> Clone for OneshotSender<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T> OneshotSender<T> {
    pub(crate) fn send(&self, value: T) {
        let waker = {
            let mut st = self.0.borrow_mut();
            if st.value.is_some() {
                return;
            }
            st.value = Some(value);
            st.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }
}

/// Single-threaded `wasm32` oneshot future receiver.
pub(crate) struct OneshotReceiver<T>(Rc<RefCell<OneshotState<T>>>);

impl<T> Future for OneshotReceiver<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut st = self.0.borrow_mut();
        if let Some(val) = st.value.take() {
            return Poll::Ready(val);
        }
        st.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

pub(crate) fn oneshot<T>() -> (OneshotSender<T>, OneshotReceiver<T>) {
    let shared = Rc::new(RefCell::new(OneshotState {
        value: None,
        waker: None,
    }));
    (OneshotSender(Rc::clone(&shared)), OneshotReceiver(shared))
}

/// RAII JS `setTimeout` guard working on both `Window` and `WorkerGlobalScope`.
pub(crate) struct JsTimerGuard {
    id: Option<JsValue>,
    _closure: Option<Closure<dyn FnMut()>>,
}

impl JsTimerGuard {
    pub(crate) fn start(timeout_ms: i32, on_timeout: impl FnOnce() + 'static) -> Self {
        let mut cb_opt = Some(on_timeout);
        let closure = Closure::wrap(Box::new(move || {
            if let Some(f) = cb_opt.take() {
                f();
            }
        }) as Box<dyn FnMut()>);
        let global = js_sys::global();
        let id = Reflect::get(&global, &JsValue::from_str("setTimeout"))
            .ok()
            .and_then(|v| v.dyn_into::<Function>().ok())
            .and_then(|f| {
                f.call2(
                    &global,
                    closure.as_ref().unchecked_ref(),
                    &JsValue::from_f64(f64::from(timeout_ms.max(1))),
                )
                .ok()
            });
        Self {
            id,
            _closure: Some(closure),
        }
    }
}

impl Drop for JsTimerGuard {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            let global = js_sys::global();
            if let Ok(clear_fn) = Reflect::get(&global, &JsValue::from_str("clearTimeout"))
                && let Ok(f) = clear_fn.dyn_into::<Function>()
            {
                let _ = f.call1(&global, &id);
            }
        }
    }
}

/// Races `fut` against a JS `setTimeout` timer, cancelling the timer on drop.
///
/// # Errors
/// Returns [`WebGpuError::TimedOut`] if `fut` does not complete within `timeout_ms`.
pub(crate) async fn with_timeout<T, F: Future<Output = T>>(
    timeout_ms: i32,
    label: &str,
    fut: F,
) -> Result<T, WebGpuError> {
    let mut fut = Box::pin(fut);
    let (tx, mut timeout_rx) = oneshot::<()>();
    let _guard = JsTimerGuard::start(timeout_ms, move || tx.send(()));
    core::future::poll_fn(|cx| {
        if let Poll::Ready(val) = fut.as_mut().poll(cx) {
            return Poll::Ready(Ok(val));
        }
        if let Poll::Ready(()) = Pin::new(&mut timeout_rx).poll(cx) {
            return Poll::Ready(Err(WebGpuError::TimedOut(format!(
                "{label} timed out after {timeout_ms} ms"
            ))));
        }
        Poll::Pending
    })
    .await
}
