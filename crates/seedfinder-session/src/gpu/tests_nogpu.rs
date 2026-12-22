use std::num::NonZeroUsize;
use std::time::Duration;

use shpd_seedfinder_core::json_query;

use super::*;
use crate::{NativeSession, STATE_COMPLETED, STATE_RUNNING};

#[test]
fn without_gpu_feature_reports_unavailable_not_built_and_runs_cpu() {
    configure(None, GpuMode::Auto);
    assert!(set_mode(GpuMode::Auto));
    retry();
    let probed = info();
    assert_eq!(probed.state, GpuState::Unavailable);
    assert_eq!(probed.reason, GpuReason::NotBuilt);
    let doc: serde_json::Value = serde_json::from_str(&probed.to_json()).unwrap();
    assert_eq!(doc["state"], "unavailable");
    assert_eq!(doc["reason"], "notBuilt");
    assert!(doc["deviceName"].is_null());
    assert!(doc["backend"].is_null());

    let query = json_query::decode(r#"{"requirements":[{"item":"mimic_tooth"}]}"#).unwrap();
    let session = NativeSession::production_resumed(query, 0, 64, NonZeroUsize::new(1)).unwrap();
    assert_eq!(session.gpu_status().state, GpuState::Unavailable);
    assert_eq!(session.gpu_status().reason, GpuReason::NotBuilt);
    while session.status()[0] == STATE_RUNNING {
        let _ = session.drain_worlds(64);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(session.status()[0], STATE_COMPLETED);
    assert_eq!(session.gpu_status().state, GpuState::Unavailable);
    assert_eq!(session.gpu_status().reason, GpuReason::NotBuilt);
}
