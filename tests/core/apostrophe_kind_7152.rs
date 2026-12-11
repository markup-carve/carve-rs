//! carve#7152: the apostrophe is its own smart punctuation kind, `’` in every locale
//! (C2-I-105, C2-X-075). Ports carve-js `test/apostrophe-kind-7152.test.ts`.

use carve::api::extensions::{self, SmartQuotesOptions};
use carve::api::{self, Carve, RenderOptions};
use carve::export::{self, ExportOptions};
use serde_json::Value;

fn smart() -> RenderOptions {
    {
        let mut value = RenderOptions::default();
        value.smart_typography = true;
        value
    }
}

fn kinds(source: &str) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                if map.get("type").and_then(Value::as_str) == Some("smart_punctuation")
                    && map.get("source").and_then(Value::as_str) == Some("'")
                {
                    out.push(map["kind"].as_str().unwrap_or("").to_string());
                }
                map.values().for_each(|c| walk(c, out));
            }
            Value::Array(list) => list.iter().for_each(|c| walk(c, out)),
            _ => {}
        }
    }
    let tree: Value = serde_json::from_str(&carve::tree_json(source, &smart())).unwrap();
    let mut out = Vec::new();
    walk(&tree, &mut out);
    out
}

fn localized(source: &str, options: &SmartQuotesOptions) -> String {
    let mut host = Carve::new();
    host.register(extensions::smart_quotes(options.clone()))
        .unwrap();
    host.render(source, &smart()).unwrap()
}

fn locale(name: &str) -> SmartQuotesOptions {
    {
        let mut value = SmartQuotesOptions::default();
        value.locale = Some(name.into());
        value
    }
}

#[test]
fn the_kind_goes_to_a_quote_between_two_word_characters_and_before_an_ascii_digit() {
    assert_eq!(
        kinds("It's 'q' '90s x{%c%}'s é'1\n"),
        [
            "apostrophe",
            "left_single_quote",
            "right_single_quote",
            "apostrophe",
            "apostrophe",
            "apostrophe"
        ]
    );
    // A mark, an atom and a bracket are no neighbors (C2-I-104).
    assert_eq!(
        kinds("*It*'s `x`'s [b](/u)'s x'*s*\n"),
        ["right_single_quote"; 4]
    );
}

#[test]
fn the_apostrophe_keeps_its_glyph_under_each_locale() {
    for (name, html) in [
        ("en", "<p>It’s “q” ‘x’</p>"),
        ("de", "<p>It’s „q“ ‚x‘</p>"),
        ("fr", "<p>It’s «&nbsp;q&nbsp;» ‹&nbsp;x&nbsp;›</p>"),
        ("ja", "<p>It’s 「q」 『x』</p>"),
    ] {
        assert_eq!(localized("It's \"q\" 'x'\n", &locale(name)), html, "{name}");
    }
}

#[test]
fn close_single_quote_of_the_call_sets_the_apostrophe() {
    let options = {
        let mut value = locale("de");
        value.close_single_quote = Some("!".into());
        value
    };
    assert_eq!(localized("It's 'x'\n", &options), "<p>It!s ‚x!</p>");
}

#[test]
fn the_locale_reaches_heading_ids_plain_text_and_markdown() {
    assert_eq!(
        localized("# It's\n", &locale("de")),
        "<section id=\"It-s\">\n  <h1>It’s</h1>\n</section>"
    );
    let tree = api::parse("It's 'x'\n", &(smart()).parse_options()).unwrap();
    let options = {
        let mut value = ExportOptions::default();
        value.quote_glyphs = Some(extensions::QuoteGlyphs::new("„", "“", "‚", "‘"));
        value
    };
    for target in [export::Target::Markdown, export::Target::Plain] {
        let out = export::export_to(target, &tree, &options).unwrap();
        assert_eq!(out.output, "It’s ‚x‘\n", "{target:?}");
    }
}

#[test]
fn the_apostrophe_writes_back_as_typed() {
    for source in ["It's '90s\n", "x{% c %}'s\n"] {
        assert_eq!(
            Carve::new()
                .format(source, &carve::api::FormatOptions::default())
                .unwrap(),
            source
        );
    }
}
