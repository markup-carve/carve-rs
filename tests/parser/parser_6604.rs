//! C2-I-118: a closer can see through plain brackets that form no construct.
use carve::RenderOptions;
use serde_json::Value;

#[test]
fn strong_closes_across_unformed_brackets_near_depth_cap() {
    let line = format!("{}*/}}^[x]{}", "[".repeat(198), "]".repeat(199));
    let source = format!("{line}\n{line}");
    let expected = format!(
        "<p>{}<strong>/}}^[x]{}\n{}</strong>/}}^[x]{}</p>",
        "[".repeat(198),
        "]".repeat(199),
        "[".repeat(198),
        "]".repeat(199),
    );
    assert_eq!(
        carve::try_render(&source, &RenderOptions::default()).unwrap(),
        expected
    );

    let tree: Value =
        serde_json::from_str(&carve::tree_json(&source, &RenderOptions::default())).unwrap();
    let children = tree["children"][0]["children"].as_array().unwrap();
    assert_eq!(children.iter().filter(|n| n["type"] == "strong").count(), 1);
}

#[test]
fn repeated_capped_closers_keep_the_first_pair() {
    let source = format!(
        "*{}{}{}",
        "[".repeat(199),
        "x* ".repeat(100),
        "]".repeat(199)
    );
    let tree: Value =
        serde_json::from_str(&carve::tree_json(&source, &RenderOptions::default())).unwrap();
    let children = tree["children"][0]["children"].as_array().unwrap();
    assert_eq!(children[0]["type"], "strong");
    assert_eq!(children.iter().filter(|n| n["type"] == "strong").count(), 1);
}
