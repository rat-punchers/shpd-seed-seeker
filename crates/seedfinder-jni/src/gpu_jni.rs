//! Thin Android JNI exports for GPU configuration, probing, and live
//! per-session telemetry (`JniBindings.gpu*`).

use std::path::Path;

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JLongArray};
use jni::sys::{jint, jlong};
use shpd_seedfinder_session::{gpu, registry};

use crate::{throw_illegal_argument, throw_illegal_state, utf8_response};

/// Configures the crash-marker directory (`stateDir`, empty array disables it)
/// and initial GPU mode (`0 = off`, `1 = auto`) without touching the GPU.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_seedseeker_app_engine_JniBindings_gpuConfigure<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    state_dir: JByteArray<'local>,
    mode: jint,
) {
    let Some(mode) = gpu::GpuMode::from_raw(mode) else {
        throw_illegal_argument(&mut env, format!("invalid GPU mode: {mode}"));
        return;
    };
    let path_string = if state_dir.is_null() {
        None
    } else {
        let bytes = match env.convert_byte_array(&state_dir) {
            Ok(bytes) => bytes,
            Err(error) => {
                throw_illegal_argument(&mut env, format!("invalid stateDir array: {error}"));
                return;
            }
        };
        if bytes.is_empty() {
            None
        } else {
            let Ok(text) = String::from_utf8(bytes) else {
                throw_illegal_argument(&mut env, "stateDir is not valid UTF-8");
                return;
            };
            Some(text)
        }
    };
    gpu::configure(path_string.as_deref().map(Path::new), mode);
}

/// Sets the process-wide GPU mode immediately (`0 = off`, `1 = auto`).
/// Returns `0` when the GPU is quiet or `1` if submitted work is still
/// draining after 250 ms. Throws `IllegalArgumentException` for invalid modes.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_seedseeker_app_engine_JniBindings_gpuSetMode<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    mode: jint,
) -> jint {
    let Some(mode) = gpu::GpuMode::from_raw(mode) else {
        throw_illegal_argument(&mut env, format!("invalid GPU mode: {mode}"));
        return -1;
    };
    jint::from(!gpu::set_mode(mode))
}

/// Returns the UTF-8 JSON `gpu_info` document. Blocking in mode `1` on first
/// call; call off the UI thread. Never touches the GPU in mode `0`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_seedseeker_app_engine_JniBindings_gpuInfo<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> JByteArray<'local> {
    let document = gpu::info().to_json();
    utf8_response(&mut env, &document, "gpu info document")
}

/// Forgets every failure except `checkFailed` and deletes any leftover crash
/// marker so the next probe or search tries again.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_seedseeker_app_engine_JniBindings_gpuRetry<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    gpu::retry();
}

/// Returns `[state, reason, screened, passed]` for a search session handle,
/// throwing `IllegalStateException` if the handle is unknown or closed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_seedseeker_app_engine_JniBindings_gpuStatus<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JLongArray<'local> {
    let Some(session) = registry().get(handle) else {
        throw_illegal_state(&mut env, "unknown or closed native search handle");
        return JLongArray::default();
    };
    let status = session.gpu_status();
    let raw = [
        status.state as i64,
        status.reason as i64,
        i64::try_from(status.screened).unwrap_or(i64::MAX),
        i64::try_from(status.passed).unwrap_or(i64::MAX),
    ];
    let array = match env.new_long_array(4) {
        Ok(array) => array,
        Err(error) => {
            throw_illegal_state(
                &mut env,
                format!("cannot allocate gpu status array: {error}"),
            );
            return JLongArray::default();
        }
    };
    if let Err(error) = env.set_long_array_region(&array, 0, &raw) {
        throw_illegal_state(
            &mut env,
            format!("cannot populate gpu status array: {error}"),
        );
        return JLongArray::default();
    }
    array
}
