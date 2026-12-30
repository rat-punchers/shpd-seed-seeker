//! Native cluster lifecycle shared by Swift and `WinUI`.

use crate::{INTERNAL, INVALID, clear_outputs, request_slice, return_packet};

/// Executes a UTF-8 cluster request and returns a JSON status packet.
#[unsafe(no_mangle)]
pub extern "C" fn seedfinder_cluster(
    request: *const u8,
    request_len: usize,
    out_packet: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    clear_outputs(out_packet, out_len);
    std::panic::catch_unwind(|| {
        if out_packet.is_null() || out_len.is_null() {
            return INVALID;
        }
        let Some(bytes) = request_slice(request, request_len) else {
            return INVALID;
        };
        return_packet(shpd_seedfinder_cluster::command(bytes), out_packet, out_len)
    })
    .unwrap_or(INTERNAL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;

    #[test]
    fn lifecycle_returns_owned_json_and_checks_output_pointers() {
        let request = br#"{"type":"status"}"#;
        let mut output = ptr::null_mut();
        let mut len = 0;
        assert_eq!(
            seedfinder_cluster(
                request.as_ptr(),
                request.len(),
                &raw mut output,
                &raw mut len
            ),
            crate::OK
        );
        assert!(!output.is_null());
        // SAFETY: the ABI returned a successful packet with its exact length.
        let bytes = unsafe { std::slice::from_raw_parts(output, len) };
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(bytes).unwrap()["state"],
            "idle"
        );
        crate::seedfinder_buffer_free(output, len);
        assert_eq!(
            seedfinder_cluster(
                request.as_ptr(),
                request.len(),
                ptr::null_mut(),
                &raw mut len
            ),
            INVALID
        );
        assert_eq!(len, 0);
    }
}
