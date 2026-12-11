//! Markdown export keeps a safe `#` in a panel caption and escapes it only where it
//! would open an ATX heading (CARVE-P11-025, carve#7081).
//! Port of carve-rs 0.1.14 `tests/a_panel_caption_number_stays_literal.rs::the_non_html_targets_agree`.

use carve::api::{self, ParseOptions, json::call};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};

fn markdown(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

fn read_back_types(markdown: &str) -> Vec<String> {
    let result: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": markdown}).to_string(),
    ))
    .unwrap();
    let source = result["ok"]["source"].as_str().unwrap_or("");
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let tree: Value = serde_json::from_str(&api::encode_tree(&tree)).unwrap();
    tree["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|node| node["type"].as_str().unwrap_or("").to_string())
        .collect()
}

fn group(host: &str, caption: &str) -> String {
    format!("::: figure\n{host}\n^ {caption}\n:::\n^ Figure #: Group\n")
}

const HOSTS: [&str; 4] = ["![one](a.png)", "```\nc\n```", "> q", "| a |"];

#[test]
fn writes_the_released_output() {
    assert_eq!(
        markdown(&group("![one](a.png)", "Panel #: One")),
        "![one](a.png)\n\n*Panel #: One*\n\n**Figure 1: Group**\n"
    );
}

#[test]
fn escapes_the_hash_only_where_it_would_open_a_heading() {
    let leads = ["", "Panel ", "A ", "x: ", "(", "*b* ", "`c` "];
    let trails = ["", ": One", " One", ":", " #", ".", "\tx", " # y"];
    let mut checked = 0;
    for host in HOSTS {
        for lead in leads {
            for trail in trails {
                let source = group(host, &format!("{lead}#{trail}"));
                let output = markdown(&source);
                for line in output.split('\n') {
                    if let Some(rest) = line.find("\\#").map(|at| (at, &line[at + 2..])) {
                        assert_eq!(rest.0, 0, "{source:?}: {output:?}");
                        assert!(
                            rest.1.is_empty() || rest.1.starts_with([' ', '\t']),
                            "{source:?}: {output:?}"
                        );
                    }
                }
                assert!(
                    !read_back_types(&output).iter().any(|t| t == "heading"),
                    "{source:?}: {output:?}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 224);
}

#[test]
fn a_flattened_panel_caption_starts_no_other_block() {
    let starters = ["#", "# x", "## y", "- x", "+ x", "> x", "1. x", "***"];
    let mut checked = 0;
    for starter in starters {
        for pad in 0..36 {
            let source = group("| a |", &format!("{starter}{}", " z".repeat(pad)));
            let output = markdown(&source);
            assert_eq!(
                read_back_types(&output),
                ["table", "paragraph", "paragraph"],
                "{source:?}: {output:?}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 288);
}
