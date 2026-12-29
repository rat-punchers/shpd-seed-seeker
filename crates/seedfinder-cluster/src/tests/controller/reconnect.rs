use super::{INVITE, SESSION, claim, connect, receive, shutdown, wait_until};
use serde_json::json;
use tungstenite::protocol::{CloseFrame, frame::coding::CloseCode};

#[test]
fn losing_the_first_roster_never_replays_the_private_link() {
    let _session = SESSION.lock().unwrap();
    let (listener, first, generation) = claim();
    drop(first);
    let mut retry = connect(&listener);
    assert_eq!(
        receive(&mut retry),
        json!({
            "type":"hello","role":"host","version":1,"engine":crate::wire::engine(),
            "token":generation,"resume":true
        })
    );
    retry
        .close(Some(CloseFrame {
            code: CloseCode::from(4002),
            reason: generation.clone().into(),
        }))
        .unwrap();
    let view = wait_until(|view| view["state"] == "error");
    assert!(view["error"].as_str().unwrap().contains("another tab"));
    assert!(!view.to_string().contains(&generation));
    assert!(!view.to_string().contains(INVITE));
    assert_eq!(shutdown().state, "idle");
}
