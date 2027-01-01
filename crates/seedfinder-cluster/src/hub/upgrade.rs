//! Native clients and same-origin pages use the normal host policy. The
//! production site can help via SSH forwarding or Tailscale Serve, but
//! cannot take over a controller through that cross-origin connection.
use super::{
    accept::UpgradePolicy,
    validate::{matches_host, matches_origin},
};
use tungstenite::{
    handshake::server::Request,
    http::{Method, StatusCode, uri::Authority},
};

fn tailnet_host(host: &str) -> bool {
    let Ok(authority) = host.parse::<Authority>() else {
        return false;
    };
    !host.contains('@')
        && authority
            .host()
            .strip_suffix(".ts.net")
            .is_some_and(|name| {
                name.contains('.')
                    && name.split('.').all(|part| {
                        !part.is_empty()
                            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    })
            })
}

pub(super) fn check(
    req: &Request,
    policy: &UpgradePolicy,
    loopback: bool,
) -> Result<bool, StatusCode> {
    let mut hosts = req.headers().get_all("host").iter();
    let host = match (hosts.next(), hosts.next()) {
        (Some(h), None) => h.to_str().map_err(|_| StatusCode::FORBIDDEN)?,
        _ => return Err(StatusCode::FORBIDDEN),
    };
    let mut origins = req.headers().get_all("origin").iter();
    let origin = match (origins.next(), origins.next()) {
        (None, _) => None,
        (Some(o), None) => Some(o.to_str().map_err(|_| StatusCode::FORBIDDEN)?),
        _ => return Err(StatusCode::FORBIDDEN),
    };
    let public_helper = loopback && origin == Some(crate::pool::DEFAULT_ORIGIN);
    if req.method() != Method::GET
        || !(matches_host(
            Some(host),
            policy.expected_host.as_deref(),
            policy.bound_port,
        ) || (public_helper && tailnet_host(host)))
        || !(public_helper || matches_origin(origin, host, policy.origin.as_deref()))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if req.uri().path() != "/cluster/socket" {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(public_helper)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::HubInfo;
    use std::sync::Arc;

    #[test]
    fn proxy_exception_requires_loopback_exact_site_and_tailnet_host() {
        let policy = UpgradePolicy {
            origin: Some("http://127.0.0.1:46003".into()),
            expected_host: Some("127.0.0.1:46003".into()),
            bound_port: 46003,
            info: Arc::new(HubInfo::new("Desk".into(), crate::wire::engine(), 46003)),
        };
        let check_origin = |origin: &str, host: &str, local| {
            let req = Request::builder()
                .uri("/cluster/socket")
                .header("Host", host)
                .header("Origin", origin)
                .body(())
                .unwrap();
            check(&req, &policy, local)
        };
        let site = crate::pool::DEFAULT_ORIGIN;
        let proxy = "desktop.example.ts.net";
        assert_eq!(check_origin(site, proxy, true), Ok(true));
        assert_eq!(check_origin(site, "127.0.0.1:46003", true), Ok(true));
        assert!(check_origin(site, proxy, false).is_err());
        assert!(check_origin("https://unrelated.test", proxy, true).is_err());
        assert!(check_origin(site, "desktop.example.ts.net.invalid", true).is_err());
    }
}

#[cfg(test)]
mod roles {
    use super::super::state::{Action, ConnId, HubState};
    use serde_json::json;

    #[test]
    fn public_browser_cannot_claim_the_controller() {
        let mut state = HubState::new().unwrap();
        let hello = json!({"type":"hello","version":1,"role":"host",
            "engine":crate::wire::engine(),"token":state.host_token(),"generation":"a".repeat(32)})
        .to_string();
        let (ok, actions) = state.receive(ConnId(1), &hello, true);
        assert!(!ok);
        assert!(matches!(
            actions.as_slice(),
            [Action::Close { code: 4003, .. }]
        ));
        assert!(!state.host_online());
        assert!(state.receive(ConnId(2), &hello, false).0);
    }
}
