// carve#6272: `smart_typography_tree` against the shared cases of C2-T-061.
use carve::api::{self, TreeTypographyOptions};
use serde_json::{Value, json};
use std::time::Instant;

fn shared_cases() -> Vec<Value> {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/spec-conformance/tree-typography.json"
    ))
    .expect("tree typography cases");
    let file: Value = serde_json::from_str(&text).expect("json");
    file["cases"].as_array().expect("cases").clone()
}

fn transform(tree: &Value, locale: &str) -> Value {
    let tree =
        api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).expect("valid tree");
    let mut options = TreeTypographyOptions::default();
    options.locale = Some(locale);
    let out = api::smart_typography_tree(&tree, options).expect("transform");
    serde_json::from_str(&api::encode_tree(&out)).expect("json")
}

fn paragraph(text: &str) -> Value {
    json!({"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[{"type":"text","value":text}]}
    ]})
}

fn text_of(tree: &Value) -> String {
    tree["children"][0]["children"][0]["value"]
        .as_str()
        .expect("text")
        .to_owned()
}

#[test]
fn c2_t_061_shared_cases() {
    for case in shared_cases() {
        let name = case["name"].as_str().expect("name");
        let locale = case["locale"].as_str().unwrap_or("en");
        let input = api::decode_tree(&case["input"].to_string(), &api::TreeReadOptions::default())
            .expect("valid input");
        let before = api::encode_tree(&input);
        let mut options = TreeTypographyOptions::default();
        options.locale = Some(locale);
        let out = api::smart_typography_tree(&input, options).expect("transform");
        let got: Value = serde_json::from_str(&api::encode_tree(&out)).expect("json");
        assert_eq!(got, case["expected"], "{name}");
        assert_eq!(
            api::encode_tree(&input),
            before,
            "{name}: the input tree changed"
        );
        assert_eq!(
            transform(&got, locale),
            got,
            "{name}: reapplying changed the tree"
        );
    }
}

#[test]
fn c2_t_061_adjacent_text_nodes_read_as_one_text() {
    let tree = json!({"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":"a -"},{"type":"text","value":"- \"b"},
            {"type":"text","value":"\" see www.x.test/a"},{"type":"text","value":"--b..."}
        ]}
    ]});
    let got = transform(&tree, "en");
    let values: Vec<&str> = got["children"][0]["children"]
        .as_array()
        .expect("children")
        .iter()
        .map(|n| n["value"].as_str().expect("text"))
        .collect();
    assert_eq!(
        values,
        [
            "a \u{2013}",
            " \u{201c}b",
            "\u{201d} see www.x.test/a",
            "--b\u{2026}"
        ]
    );
}

#[test]
fn c2_t_061_a_node_between_texts_closes_a_quote() {
    let tree = json!({"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":"\""},{"type":"code","value":"x"},{"type":"text","value":"\" it's"}
        ]}
    ]});
    let got = transform(&tree, "de");
    assert_eq!(got["children"][0]["children"][0]["value"], "\u{201e}");
    assert_eq!(got["children"][0]["children"][1]["value"], "x");
    assert_eq!(
        got["children"][0]["children"][2]["value"],
        "\u{201c} it\u{2019}s"
    );
}

#[test]
fn c2_t_061_dash_and_dot_runs() {
    let cases = [
        ("a--b", "a\u{2013}b"),
        ("a---b", "a\u{2014}b"),
        ("a-----b", "a\u{2014}\u{2013}b"),
        ("a-------b", "a\u{2014}\u{2013}\u{2013}b"),
        ("a....", "a\u{2026}."),
        ("a......", "a\u{2026}\u{2026}"),
        ("http://x.test/a...", "http://x.test/a\u{2026}"),
        ("http://x.test/?q=...", "http://x.test/?q=..."),
        ("it's '90 \"x\"", "it\u{2019}s \u{2019}90 \u{201c}x\u{201d}"),
    ];
    for (input, want) in cases {
        assert_eq!(
            text_of(&transform(&paragraph(input), "en")),
            want,
            "{input}"
        );
    }
}

#[test]
fn c2_t_061_unknown_locale_uses_english_and_language_falls_back() {
    assert_eq!(
        text_of(&transform(&paragraph("\"a\""), "xx")),
        "\u{201c}a\u{201d}"
    );
    assert_eq!(
        text_of(&transform(&paragraph("\"a\""), "de_AT")),
        "\u{201e}a\u{201c}"
    );
    assert_eq!(
        text_of(&transform(&paragraph("\"a\""), "DE-ch")),
        "\u{ab}a\u{bb}"
    );
}

#[test]
fn c2_t_061_metadata_text_is_a_prose_slot() {
    let tree = json!({"type":"document","astVersion":"3.0",
        "metadata":{"title":[{"type":"text","value":"\"T\" -- x"}]},
        "children":[]});
    let got = transform(&tree, "en");
    assert_eq!(
        got["metadata"]["title"][0]["value"],
        "\u{201c}T\u{201d} \u{2013} x"
    );
}

#[test]
fn c2_t_061_quote_locales_match_the_spec_data() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/spec-data/typography-locales.json"
    ))
    .expect("locales");
    let data: Value = serde_json::from_str(&text).expect("json");
    let rows = data["locales"].as_array().expect("locales");
    let locales = api::extensions::smart_quote_locales();
    assert_eq!(rows.len(), locales.len());
    for row in rows {
        let locale = row["locale"].as_str().expect("locale");
        assert!(locales.contains(&locale), "{locale} is missing");
        let g = api::extensions::QuoteGlyphs::for_locale(locale);
        let glyphs = [
            g.open_double.as_str(),
            g.close_double.as_str(),
            g.open_single.as_str(),
            g.close_single.as_str(),
        ];
        let want = ["openDouble", "closeDouble", "openSingle", "closeSingle"]
            .map(|k| row[k].as_str().expect("glyph"));
        assert_eq!(glyphs, want, "{locale}");
    }
}

#[test]
fn c2_t_061_scan_is_linear() {
    let unit = "\"a\" -- b... http://x.test/a'b?c... 'q' ";
    let small = paragraph(&unit.repeat(2_000));
    let large = paragraph(&unit.repeat(32_000));
    let time = |tree: &Value| {
        let tree =
            api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).expect("tree");
        let started = Instant::now();
        api::smart_typography_tree(&tree, TreeTypographyOptions::default()).expect("transform");
        started.elapsed().as_secs_f64()
    };
    let (small, large) = (time(&small), time(&large));
    assert!(
        large < small * 64.0 + 0.5,
        "16x input took {large:.3}s vs {small:.3}s"
    );
}
