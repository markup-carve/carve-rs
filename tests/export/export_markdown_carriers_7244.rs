//! Port of carve-js#6032 (carve#7244): opt-in Markdown container carriers.

use carve::api::{self, ParseOptions, RenderOptions, json::call};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};

fn export(source: &str, roundtrip: bool) -> (String, Vec<String>) {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let options = {
        let mut value = ExportOptions::default();
        value.roundtrip = Some(roundtrip);
        value
    };
    let result = export::to_markdown(&tree, &options).unwrap();
    let codes = result
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    (result.output, codes)
}

fn markdown(source: &str) -> String {
    export(source, true).0
}

fn codes(source: &str) -> Vec<String> {
    export(source, true).1
}

fn reimport(source: &str) -> String {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": markdown(source)}).to_string(),
    ))
    .unwrap();
    response["ok"]["source"].as_str().unwrap().to_string()
}

fn render(source: &str) -> String {
    api::render(source, &RenderOptions::default()).unwrap()
}

#[test]
fn writes_the_admonition_carrier_and_keeps_the_default_output() {
    let source = "::: note\nBody.\n:::\n";
    assert_eq!(
        markdown(source),
        "<!-- carve: ::: note -->\nBody.\n\n<!-- carve: ::: -->\n"
    );
    assert_eq!(export(source, false).0, "Body.\n");
    assert_eq!(reimport(source), source);
    assert_eq!(
        render(&reimport(source)),
        "<aside class=\"admonition note\" aria-label=\"Note\">\n  <p>Body.</p>\n</aside>"
    );
}

#[test]
fn derives_nested_attributed_and_sibling_fences_from_canonical_source() {
    let nested = "::: note\n:::: tip\nInner.\n::::\n\nAfter.\n:::\n";
    assert!(markdown(nested).contains("<!-- carve: :::: tip -->"));
    assert_eq!(render(&reimport(nested)), render(nested));
    let attributed = "{#foo .custom}\n::: tip \"Head\" [Label]\nBody.\n:::\n";
    assert!(
        markdown(attributed)
            .contains("<!-- carve: {#foo .custom} -->\n<!-- carve: ::: tip \"Head\" [Label] -->")
    );
    assert_eq!(reimport(attributed), attributed);
    for source in [
        "::: note\nOne.\n:::\n\n::: warning\nTwo.\n:::\n",
        "- Item.\n\n   ::: note\n   Body.\n   :::\n",
    ] {
        assert_eq!(render(&reimport(source)), render(source), "{source:?}");
    }
    let mixed = "::: note\n::: wrapper\nInside.\n:::\n:::\n";
    let (output, lost) = export(mixed, true);
    assert!(output.contains("<!-- carve: ::: note -->"));
    assert!(!output.contains("<!-- carve: :::: wrapper -->"));
    assert!(lost.iter().any(|c| c == "markdown-container-flattened"));
    for inner in ["::: |\nline\n:::", "::: figure\n![x](x.png)\n:::"] {
        let source = format!("::: note\n{inner}\n:::\n");
        assert!(
            codes(&source)
                .iter()
                .any(|c| c == "markdown-container-flattened"),
            "{source:?}"
        );
    }
}

#[test]
fn carries_other_colon_fence_containers() {
    let wrapper = "::: wrapper\nx\n:::\n";
    assert_eq!(
        markdown(wrapper),
        "<!-- carve: ::: wrapper -->\nx\n\n<!-- carve: ::: -->\n"
    );
    assert!(
        codes(wrapper)
            .iter()
            .any(|c| c == "markdown-container-flattened")
    );
    assert_eq!(
        markdown("::: |\nx\n:::\n"),
        "<!-- carve: ::: | -->\nx\n\n<!-- carve: ::: -->\n"
    );
    let figure = "::: figure\n![x](x.png)\n:::\n^ Figure #: G\n";
    assert_eq!(
        markdown(figure),
        "<!-- carve: ::: figure -->\n![x](x.png)\n\n<!-- carve: ::: -->\n<!-- carve: ^ Figure #: G -->\n**Figure 1: G**\n"
    );
    assert!(
        codes(figure)
            .iter()
            .any(|c| c == "markdown-caption-flattened")
    );
    for source in [
        "{#x}\n::: |\nline\n:::\n",
        "{#x}\n::: figure\n![x](x.png)\n:::\n",
    ] {
        assert!(
            codes(source)
                .iter()
                .any(|c| c == "markdown-attributes-dropped"),
            "{source:?}"
        );
    }
    for roundtrip in [false, true] {
        assert!(
            export("{#x}\n- item\n", roundtrip)
                .1
                .iter()
                .any(|c| c == "markdown-attributes-dropped")
        );
    }
}

#[test]
fn a_comment_closer_in_the_opener_is_escaped() {
    assert_eq!(
        markdown("::: note [a-->b]\nx\n:::\n"),
        "<!-- carve: ::: note [a--\\>b] -->\n**a-->b**\n\nx\n\n<!-- carve: ::: -->\n"
    );
}

#[test]
fn carries_1000_varied_admonitions_through_gfm_import() {
    let kinds = [
        "note", "tip", "warning", "danger", "info", "success", "example", "quote",
    ];
    let mut checked = 0;
    for kind in kinds {
        for index in 0..125 {
            let source = format!("::: {kind}\nBody {index}.\n:::\n");
            assert_eq!(
                markdown(&source),
                format!("<!-- carve: ::: {kind} -->\nBody {index}.\n\n<!-- carve: ::: -->\n")
            );
            assert_eq!(reimport(&source), source);
            checked += 1;
        }
    }
    assert_eq!(checked, 1000);
}

#[test]
fn only_the_markdown_export_reads_roundtrip() {
    let tree = api::parse("::: note\nBody.\n:::\n", &ParseOptions::default()).unwrap();
    let options = {
        let mut value = ExportOptions::default();
        value.roundtrip = Some(true);
        value
    };
    assert!(export::to_plain_text(&tree, &options).is_err());
    assert!(export::to_ansi(&tree, &options).is_err());
}
