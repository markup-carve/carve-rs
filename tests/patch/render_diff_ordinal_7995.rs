use carve::api::{self, ParseOptions, RenderOptions};

fn diff(before: &str, after: &str) -> String {
    let opts = ParseOptions::default();
    let old = api::parse(before, &opts).expect("before parses");
    let next = api::parse(after, &opts).expect("after parses");
    api::render_diff(&old, &next, &RenderOptions::default()).expect("diff renders")
}

#[test]
fn a_kept_item_after_a_deleted_item_keeps_its_live_ordinal() {
    assert_eq!(
        diff("1. A\n2. B\n", "1. B\n"),
        "<ol>\n  <li><del class=\"carve-diff\">A</del></li>\n  <li value=\"1\">B</li>\n</ol>"
    );
}

#[test]
fn the_live_ordinal_counts_from_the_after_list_start() {
    let html = diff("3. A\n4. B\n5. C\n", "3. B\n4. C\n");
    assert!(html.contains("<li value=\"3\">B</li>"), "{html}");
    assert!(html.contains("<li value=\"4\">C</li>"), "{html}");
}

#[test]
fn a_bullet_list_takes_no_value() {
    let html = diff("- A\n- B\n", "- B\n");
    assert!(!html.contains("value="), "{html}");
}
