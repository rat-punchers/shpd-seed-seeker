//! Panic-contained C ABI exports for GPU configuration, probing, and live
//! per-session telemetry (`seedfinder_gpu_*`).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::ptr;

use shpd_seedfinder_session::{gpu, registry};

use crate::{INTERNAL, INVALID, OK, UNKNOWN_HANDLE, clear_outputs, return_packet};

/// Mode: `0 = off`, `1 = auto`. Any other value returns `-1`.
/// Call once at launch. Does not touch the GPU. `state_dir`: UTF-8 path of an
/// existing, writable, private directory for the crash marker; `NULL` (with
/// `state_dir_len == 0`) or an empty slice disables it.
#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn seedfinder_gpu_configure(
    state_dir: *const u8,
    state_dir_len: usize,
    mode: i32,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(mode) = gpu::GpuMode::from_raw(mode) else {
            return INVALID;
        };
        let dir_path = if state_dir.is_null() {
            if state_dir_len != 0 {
                return INVALID;
            }
            None
        } else if state_dir_len == 0 {
            None
        } else {
            // SAFETY: the C contract requires `state_dir` to reference
            // `state_dir_len` readable bytes when non-null and non-empty.
            let bytes = unsafe { std::slice::from_raw_parts(state_dir, state_dir_len) };
            let Ok(text) = std::str::from_utf8(bytes) else {
                return INVALID;
            };
            Some(Path::new(text))
        };
        gpu::configure(dir_path, mode);
        OK
    }))
    .unwrap_or(INTERNAL)
}

/// Applies at once, also to a running search. With `0`, stops new GPU work,
/// then waits up to 250 ms for submitted work. Returns `0` when the GPU is
/// quiet, `1` if work is still running after that, `-1` for an invalid mode.
#[unsafe(no_mangle)]
pub extern "C" fn seedfinder_gpu_set_mode(mode: i32) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(mode) = gpu::GpuMode::from_raw(mode) else {
            return INVALID;
        };
        if gpu::set_mode(mode) { OK } else { 1 }
    }))
    .unwrap_or(INTERNAL)
}

/// Mode `1`: probes on first call, then answers from cache. May take seconds:
/// never call on the main thread. Mode `0`: never probes; cached answer or
/// `"unknown"`. Free with `seedfinder_buffer_free`.
#[unsafe(no_mangle)]
pub extern "C" fn seedfinder_gpu_info(out_packet: *mut *mut u8, out_len: *mut usize) -> i32 {
    clear_outputs(out_packet, out_len);
    catch_unwind(AssertUnwindSafe(|| {
        if out_packet.is_null() || out_len.is_null() {
            return INVALID;
        }
        return_packet(gpu::info().to_json().into_bytes(), out_packet, out_len)
    }))
    .unwrap_or(INTERNAL)
}

/// Forgets every failure except `checkFailed`, and the crash marker, so the
/// next use probes again.
#[unsafe(no_mangle)]
pub extern "C" fn seedfinder_gpu_retry() -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        gpu::retry();
        OK
    }))
    .unwrap_or(INTERNAL)
}

/// Writes `[state, reason, screened, passed]` for the session into `out_status`,
/// which must reference four writable `i64` slots. Same return codes as
/// `seedfinder_status`.
#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn seedfinder_gpu_status(handle: i64, out_status: *mut i64) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out_status.is_null() {
            return INVALID;
        }
        let Some(session) = registry().get(handle) else {
            return UNKNOWN_HANDLE;
        };
        let status = session.gpu_status();
        let raw = [
            status.state as i64,
            status.reason as i64,
            i64::try_from(status.screened).unwrap_or(i64::MAX),
            i64::try_from(status.passed).unwrap_or(i64::MAX),
        ];
        // SAFETY: `out_status` points to space for four `i64` values by contract.
        unsafe { ptr::copy_nonoverlapping(raw.as_ptr(), out_status, raw.len()) };
        OK
    }))
    .unwrap_or(INTERNAL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{seedfinder_buffer_free, seedfinder_close, seedfinder_start_resumed_search};

    fn read_and_free(ptr: *mut u8, len: usize) -> Vec<u8> {
        // SAFETY: produced by `return_packet`.
        let out = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
        seedfinder_buffer_free(ptr, len);
        out
    }

    #[test]
    fn gpu_ffi_validates_inputs_and_reports_expected_codes() {
        assert_eq!(seedfinder_gpu_configure(ptr::null(), 0, 2), INVALID);
        assert_eq!(seedfinder_gpu_configure(ptr::null(), 4, 0), INVALID);
        let bad_utf8 = [0xff_u8, 0xfe];
        assert_eq!(
            seedfinder_gpu_configure(bad_utf8.as_ptr(), bad_utf8.len(), 0),
            INVALID
        );
        assert_eq!(seedfinder_gpu_configure(ptr::null(), 0, 0), OK);
        assert_eq!(seedfinder_gpu_set_mode(-1), INVALID);
        assert_eq!(seedfinder_gpu_set_mode(2), INVALID);
        assert_eq!(seedfinder_gpu_set_mode(0), OK);
        assert_eq!(seedfinder_gpu_retry(), OK);

        assert_eq!(
            seedfinder_gpu_info(ptr::null_mut(), ptr::null_mut()),
            INVALID
        );
        let mut ptr_out: *mut u8 = ptr::null_mut();
        let mut len_out: usize = 0;
        assert_eq!(seedfinder_gpu_info(&raw mut ptr_out, &raw mut len_out), OK);
        let raw = read_and_free(ptr_out, len_out);
        let doc: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        #[cfg(feature = "gpu")]
        {
            assert_eq!(doc["state"], "unknown");
            assert!(doc["reason"].is_null());
        }
        #[cfg(not(feature = "gpu"))]
        {
            assert_eq!(doc["state"], "unavailable");
            assert_eq!(doc["reason"], "notBuilt");
        }

        let mut status = [-1_i64; 4];
        assert_eq!(seedfinder_gpu_status(0, ptr::null_mut()), INVALID);
        assert_eq!(
            seedfinder_gpu_status(999_999, status.as_mut_ptr()),
            UNKNOWN_HANDLE
        );

        let query = br#"{"requirements":[{"kind":"ring"}]}"#;
        let handle = seedfinder_start_resumed_search(query.as_ptr(), query.len(), 0, 16, 1);
        assert!(handle > 0);
        assert_eq!(seedfinder_gpu_status(handle, status.as_mut_ptr()), OK);
        #[cfg(feature = "gpu")]
        {
            assert_eq!(status[0], gpu::GpuState::Off as i64);
            assert_eq!(status[1], gpu::GpuReason::None as i64);
        }
        #[cfg(not(feature = "gpu"))]
        {
            assert_eq!(status[0], gpu::GpuState::Unavailable as i64);
            assert_eq!(status[1], gpu::GpuReason::NotBuilt as i64);
        }
        seedfinder_close(handle);
    }
}
