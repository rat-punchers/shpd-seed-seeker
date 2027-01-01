//! Cloud-room invitations are requested explicitly and never appear in the
//! general controller snapshot, which other clients can log.
use serde_json::{Value, json};

/// Current helper invitation and whether the relay has listed it publicly.
#[must_use]
pub fn room_invite() -> Option<(String, bool)> {
    let controller = crate::current().controller.clone()?;
    let app = controller.shared.lock();
    if app.stopped || app.view.state != "online" {
        return None;
    }
    app.view.invite.clone()
}

/// Queue an invitation or a public progress update. A summary is accepted
/// only after the relay confirms that the current room is listed.
#[must_use]
pub fn share_room(title: &str, listed: bool, searching: bool, summary: Option<Value>) -> bool {
    share_room_options(title, true, listed, false, searching, summary)
}

/// Queue a community room update with full enable/listed/rotate/title control.
/// A summary is accepted only after the relay confirms that the current room is listed.
#[must_use]
#[allow(clippy::fn_params_excessive_bools)]
pub fn share_room_options(
    title: &str,
    enabled: bool,
    listed: bool,
    rotate: bool,
    searching: bool,
    summary: Option<Value>,
) -> bool {
    let Some(controller) = crate::current().controller.clone() else {
        return false;
    };
    let mut app = controller.shared.lock();
    if app.stopped || app.view.state != "online" || app.outbox.len() >= 32 || app.view.hosting {
        return false;
    }
    let listed = enabled && listed;
    let mut message = json!({
        "type": "community",
        "enabled": enabled,
        "listed": listed,
        "rotate": rotate,
        "title": title,
        "searching": searching,
    });
    if let Some(summary) = summary {
        if !listed || !matches!(app.view.invite, Some((_, true))) {
            return false;
        }
        message["summary"] = summary;
    }
    app.outbox.push(message);
    controller.thread.unpark();
    true
}
