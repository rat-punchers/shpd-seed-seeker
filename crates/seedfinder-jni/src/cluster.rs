//! Android bridge for the process-wide controller and helper.

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass};

/// Accepts the same JSON requests as the C and Rust interfaces.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_seedseeker_app_engine_JniBindings_cluster<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    request: JByteArray<'local>,
) -> JByteArray<'local> {
    let Some(request) = crate::utf8_argument(&mut env, &request, "cluster request") else {
        return JByteArray::default();
    };
    let Ok(response) =
        std::panic::catch_unwind(|| shpd_seedfinder_cluster::command(request.as_bytes()))
    else {
        crate::throw_illegal_state(&mut env, "cluster command failed");
        return JByteArray::default();
    };
    if let Ok(bytes) = env.byte_array_from_slice(&response) {
        bytes
    } else {
        crate::throw_illegal_state(&mut env, "cannot allocate cluster status");
        JByteArray::default()
    }
}
