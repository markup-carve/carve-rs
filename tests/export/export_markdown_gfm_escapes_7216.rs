//! Port of carve-js b6e90463 (carve#7216): keep GFM table pipes and
//! cross-line underscores safe on Markdown readback.

use carve::api::{self, ParseOptions, RenderOptions, json::call};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};

fn markdown(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

fn read_gfm(output: &str) -> String {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": output}).to_string(),
    ))
    .unwrap();
    let source = response["ok"]["source"].as_str().unwrap();
    api::render(source, &RenderOptions::default()).unwrap()
}

fn check_readback(source: &str) {
    let output = markdown(source);
    assert_eq!(
        read_gfm(&output),
        api::render(source, &RenderOptions::default()).unwrap(),
        "{source:?}: {output:?}"
    );
}

#[test]
fn restores_the_01_spelling_of_the_reported_examples() {
    assert_eq!(
        markdown("|= `a\\|b` |= z |"),
        "| `a\\\\|b` | z |\n| --- | --- |\n"
    );
    assert_eq!(markdown("/x/_y\nz_ w"), "*x*\\_y\nz\\_ w\n");
    check_readback("|= `a\\|b` |= z |");
    check_readback("/x/_y\nz_ w");
}

#[test]
fn neighboring_inlines_and_quote_context_read_back() {
    for source in [
        "|= a\\|b |= z |",
        "|= /a\\|b/ |= z |",
        "|= `a\\|b` /x/ |= z |",
        "> /x/_y\n> z_ w",
    ] {
        check_readback(source);
    }
}

#[test]
fn table_and_underscore_variants_read_back() {
    let left = ["a", "word", "3", "é", "x_", "x*", "x~", "x.", "q!", "long"];
    let right = ["b", "tail", "4", "é", "_x", "*x", "~x", ".x", "!q", "end"];
    let mut checked = 0;
    for a in left {
        for b in right {
            let value = format!("{a}\\|{b}");
            for source in [
                format!("|= `{value}` |= z |"),
                format!("|= z |= `{value}` |"),
                format!("|= h |= z |\n| `{value}` | q |"),
                format!("|= h |= z |\n| q | `{value}` |"),
                format!("|= h |= z |= q |\n| q | `{value}` | r |"),
                format!("/x/_{a}\n{b}_ w"),
                format!("lead /x/_{a}\n{b}_ w"),
                format!("/x/_{a}\n{b}_ w tail"),
                format!("{{*x*}}_{a}\n{b}_ w"),
                format!("> /x/_{a}\n> {b}_ w"),
            ] {
                check_readback(&source);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 1000);
}
