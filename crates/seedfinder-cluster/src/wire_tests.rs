use super::{JoinTarget, MAX_RANGE_SEEDS, Peer, Range, Task, endpoint, join_endpoint};

#[test]
fn endpoint_accepts_optional_room_query_and_rejects_invalid_queries() {
    let room = "AbCdEfGhIjKlMnOpQrStUvWx";
    let token = "0123456789abcdef0123456789abcdef";
    let (url, parsed) = endpoint(
        &format!("https://seedseeker.nerdcoder.xyz/join?room={room}#join={token}"),
        "/join",
        "join=",
    )
    .unwrap();
    assert_eq!(
        url.as_str(),
        format!("wss://seedseeker.nerdcoder.xyz/cluster/socket?room={room}")
    );
    assert_eq!(parsed, token);

    assert!(
        endpoint(
            &format!("https://seedseeker.nerdcoder.xyz/join?room=short#join={token}"),
            "/join",
            "join=",
        )
        .is_err()
    );
    assert!(
        endpoint(
            &format!("https://seedseeker.nerdcoder.xyz/join?room={room}&extra=1#join={token}"),
            "/join",
            "join=",
        )
        .is_err()
    );
    assert!(
        endpoint(
            &format!("https://seedseeker.nerdcoder.xyz/join?other={room}#join={token}"),
            "/join",
            "join=",
        )
        .is_err()
    );
}

#[test]
fn join_endpoint_accepts_open_lan_addresses_and_cloud_room_links() {
    let (lan, token) = join_endpoint("192.168.1.20").unwrap();
    assert_eq!(lan.as_str(), "ws://192.168.1.20:46003/cluster/socket");
    assert_eq!(token, None);

    let room = "AbCdEfGhIjKlMnOpQrStUvWx";
    let tok = "0123456789abcdef0123456789abcdef";
    let cloud_link = format!("https://seedseeker.nerdcoder.xyz/join?room={room}#join={tok}");
    let (cloud, parsed) = join_endpoint(&cloud_link).unwrap();
    assert_eq!(
        cloud.as_str(),
        format!("wss://seedseeker.nerdcoder.xyz/cluster/socket?room={room}")
    );
    assert_eq!(parsed.as_deref(), Some(tok));

    let target = JoinTarget::new(&cloud_link, "Desk", 2).unwrap();
    assert!(target.is_cloud());
    let hello: serde_json::Value = serde_json::from_str(&target.hello()).unwrap();
    assert_eq!(hello["role"], "join");
    assert_eq!(hello["token"], tok);

    // Cloud room without join token or with invalid query must be rejected.
    assert!(
        join_endpoint(&format!(
            "https://seedseeker.nerdcoder.xyz/join?room={room}"
        ))
        .is_err()
    );
    assert!(
        join_endpoint(&format!(
            "https://seedseeker.nerdcoder.xyz/join?room=short#join={tok}"
        ))
        .is_err()
    );
    assert!(join_endpoint(&format!("http://example.com/join?room={room}#join={tok}")).is_err());
}

#[test]
fn task_valid_enforces_max_range_seeds() {
    let peer = Peer {
        id: "p1".into(),
        name: "Desk".into(),
        kind: "native".into(),
        workers: 2,
        enabled: true,
        online: true,
        capacity: 2,
    };
    let make = |end| Task {
        slot: 0,
        job: -1,
        range: Range {
            start_seed: 0,
            end_seed_exclusive: end,
        },
        query_json: "{}".into(),
    };
    assert!(make(MAX_RANGE_SEEDS).valid(&peer));
    assert!(!make(MAX_RANGE_SEEDS + 1).valid(&peer));
}
