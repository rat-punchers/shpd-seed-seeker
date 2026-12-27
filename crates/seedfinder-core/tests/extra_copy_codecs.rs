//! The same wand query travels through native bridges, results files and links.
use shpd_seedfinder_core::{deep_link, json_query, results_export, wire};

#[test]
fn extra_copy_option_survives_all_query_encodings() {
    let document = r#"{
        "max_depth":19,
        "requirements":[
            {"item":"wand_disintegration","upgrade":4},
            {"item":"wand_disintegration"},
            {"item":"wand_disintegration"},
            {"kind":"wand","upgrade":{"at_least":1},"allow_extra_copies":true},
            {"kind":"wand","upgrade":{"at_least":1},"blanket":true}
        ],
        "floor_requirements":[{"depth":7,"feeling":"dark"}]
    }"#;
    let query = wire::decode_query(document.as_bytes()).unwrap();
    assert!(query.requirements[3].allow_extra_copies);
    let encoded = json_query::encode(&query);
    assert!(
        encoded["requirements"][0]
            .get("allow_extra_copies")
            .is_none()
    );
    assert_eq!(encoded["requirements"][3]["allow_extra_copies"], true);
    let file = results_export::encode(&query, &[], "test");
    assert_eq!(results_export::decode(&file).unwrap().query, query);
    let code = deep_link::encode(&query).unwrap();
    // The first six bits are the version nibble and two disabled flags.
    assert!(code.starts_with('8'));
    assert_eq!(deep_link::decode(&code).unwrap(), query);

    let mut legacy = query;
    legacy.requirements[3].allow_extra_copies = false;
    let old_code = deep_link::encode(&legacy).unwrap();
    assert!(old_code.starts_with('s')); // Version 11 with floor requirements.
    assert_eq!(deep_link::decode(&old_code).unwrap(), legacy);
}

#[test]
fn extra_copy_option_requires_a_boolean() {
    for invalid in ["1", "null", r#""true""#] {
        let document =
            format!(r#"{{"requirements":[{{"kind":"wand","allow_extra_copies":{invalid}}}]}}"#);
        assert!(json_query::decode(&document).is_err());
    }
}
