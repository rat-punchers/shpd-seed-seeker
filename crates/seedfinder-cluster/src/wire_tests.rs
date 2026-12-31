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
fn task_valid_enforces_seed_and_query_limits() {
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
    assert!(!make(0).valid(&peer));
    let mut task = make(1);
    task.query_json.clear();
    assert!(!task.valid(&peer));
    task.query_json = "é".repeat(super::MAX_QUERY_JSON_BYTES / 2);
    assert!(task.valid(&peer));
    task.query_json.push('x');
    assert!(!task.valid(&peer));
}

#[test]
fn names_and_identifiers_reject_controls_formatting_and_ambiguous_ids() {
    use super::valid_name;
    assert!(valid_name("هاتف 2 💻"));
    assert!(valid_name(&"🔎".repeat(20)));
    assert!(!valid_name(&"🔎".repeat(21)));
    assert!(!valid_name(""));
    assert!(!valid_name("  \u{2003}"));
    for c in [
        '\0',
        '\t',
        '\n',
        '\r',
        '\x1b',
        '\x7f',
        '\u{85}',
        '\u{ad}',
        '\u{61c}',
        '\u{200b}',
        '\u{200e}',
        '\u{200f}',
        '\u{2028}',
        '\u{2029}',
        '\u{202a}',
        '\u{202e}',
        '\u{2060}',
        '\u{2066}',
        '\u{2069}',
        '\u{feff}',
        '\u{13430}',
        '\u{e007f}',
    ] {
        assert!(!valid_name(&format!("Desk{c}Top")), "{c:?}");
    }
    let mut peer = Peer {
        id: String::new(),
        name: "Desk".into(),
        kind: "native".into(),
        workers: 64,
        enabled: true,
        online: true,
        capacity: 64,
    };
    for id in [
        "a.b-c_D0",
        "70df2374-219d-46b4-b0f5-a7344e76d8b8",
        &"a".repeat(64),
    ] {
        peer.id = id.into();
        assert!(peer.valid(64));
        assert!(peer.valid(128));
        assert!(!peer.valid(63));
    }
    peer.workers = 65;
    assert!(!peer.valid(128));
    peer.workers = 64;
    for id in ["", "a b", "a\t", "a/b", "å", "a\u{200e}", &"a".repeat(65)] {
        peer.id = id.into();
        assert!(!peer.valid(64));
    }
}

#[test]
fn terminal_sanitizer_drops_ansi_sequences_and_counts_unicode_scalars() {
    use super::sanitize_remote_text;
    assert_eq!(
        sanitize_remote_text("\x1b[31mred\x1b[0m\u{9b}2J", 200),
        "red"
    );
    assert_eq!(
        sanitize_remote_text("\x1b]0;title\x07Hi\x1b]8;;url\x1b\\!", 200),
        "Hi!"
    );
    assert_eq!(
        sanitize_remote_text(
            "\0a\n\r\t\x7fb\u{80}\u{85}\u{202e}\u{2066}\u{200b}\u{2028}c",
            200
        ),
        "abc"
    );
    assert_eq!(sanitize_remote_text("🔎éß!", 3), "🔎éß");
    assert_eq!(sanitize_remote_text("abc", 0), "");
    assert_eq!(sanitize_remote_text(&"é".repeat(201), 200), "é".repeat(200));
}
