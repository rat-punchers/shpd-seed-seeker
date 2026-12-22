//! Non-panicking `wgpu` error/device-lost tracking and bounded timeouts for
//! native GPU backends.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::device::GpuError;

/// Maximum wall-clock wait for a single Stage-A GPU batch or staging readback.
pub const GPU_BATCH_TIMEOUT: Duration = Duration::from_secs(5);

/// Maximum wall-clock wait for one-time GPU device/pipeline setup.
pub const GPU_SETUP_TIMEOUT: Duration = Duration::from_secs(30);

/// Process-safe latch capturing `wgpu` uncaptured errors and device-lost
/// callbacks without panicking.
#[derive(Debug, Default)]
pub(crate) struct DeviceFaultState {
    faulted: AtomicBool,
    message: Mutex<Option<String>>,
}

impl DeviceFaultState {
    /// Installs non-panicking `on_uncaptured_error` and
    /// `set_device_lost_callback` handlers on `device`.
    pub(crate) fn install(device: &wgpu::Device) -> Arc<Self> {
        let state = Arc::new(Self::default());

        let err_state = Arc::clone(&state);
        device.on_uncaptured_error(Arc::new(move |err| {
            err_state.record(format!("uncaptured wgpu error: {err}"));
        }));

        let lost_state = Arc::clone(&state);
        device.set_device_lost_callback(move |reason, msg| {
            let detail = if msg.is_empty() {
                format!("device lost ({reason:?})")
            } else {
                format!("device lost ({reason:?}): {msg}")
            };
            lost_state.record(detail);
        });

        state
    }

    fn record(&self, message: String) {
        let mut guard = self
            .message
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.is_none() {
            *guard = Some(message);
        }
        drop(guard);
        self.faulted.store(true, Ordering::Release);
    }

    #[must_use]
    pub(crate) fn is_faulted(&self) -> bool {
        self.faulted.load(Ordering::Acquire)
    }

    pub(crate) fn check(&self) -> Result<(), GpuError> {
        if !self.is_faulted() {
            return Ok(());
        }
        let msg = self
            .message
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .unwrap_or_else(|| "GPU device lost".to_owned());
        Err(GpuError::DeviceLost(msg))
    }
}

/// Polls `device` until `sub_idx` finishes within `timeout` and waits for a
/// `map_async` callback on `rx`, mapping timeouts to [`GpuError::Timeout`] and
/// device faults to [`GpuError::DeviceLost`].
pub(crate) fn poll_and_recv_map(
    device: &wgpu::Device,
    fault: Option<&DeviceFaultState>,
    sub_idx: Option<wgpu::SubmissionIndex>,
    rx: &std::sync::mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>,
    timeout: Duration,
) -> Result<(), GpuError> {
    if let Some(f) = fault {
        f.check()?;
    }
    match device.poll(wgpu::PollType::Wait {
        submission_index: sub_idx,
        timeout: Some(timeout),
    }) {
        Ok(_) => {}
        Err(wgpu::PollError::Timeout) => {
            return Err(GpuError::Timeout(format!(
                "GPU poll exceeded {}ms timeout",
                timeout.as_millis()
            )));
        }
        Err(err) => {
            if let Some(f) = fault {
                f.check()?;
            }
            return Err(GpuError::BufferReadback(format!(
                "device poll failed: {err}"
            )));
        }
    }
    if let Some(f) = fault {
        f.check()?;
    }
    match rx.recv_timeout(timeout) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => {
            if let Some(f) = fault {
                f.check()?;
            }
            Err(GpuError::BufferReadback(format!(
                "buffer map failed: {err}"
            )))
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(GpuError::Timeout(format!(
            "GPU map callback exceeded {}ms timeout",
            timeout.as_millis()
        ))),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            if let Some(f) = fault {
                f.check()?;
            }
            Err(GpuError::DeviceLost("GPU map callback disconnected".into()))
        }
    }
}
