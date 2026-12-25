//! C2-M-040 (carve#8195): a cell style is read as declarations, and its
//! alignment declarations give the alignment.
use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};

fn imported(html: &str) -> (String, Vec<String>) {
    let request = json!({"call": "importDocument", "from": "html", "source": html});
    let result: Value =
        serde_json::from_str(&api::json::call(&request.to_string())).expect("JSON response");
    let codes = result["ok"]["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["code"].as_str().map(str::to_owned))
        .collect();
    (
        result["ok"]["source"].as_str().unwrap_or("").to_owned(),
        codes,
    )
}

fn cell(style: &str) -> String {
    imported(&format!(
        "<table><tr><td style=\"{style}\">a</td></tr></table>"
    ))
    .0
}

#[test]
fn an_alignment_only_style_gives_the_alignment_and_leaves_no_style() {
    for style in [
        "text-align:right",
        "text-align: right",
        "text-align: right;",
        "TEXT-ALIGN : Right ;",
        "text-align: right !important",
        "text-align: right ! IMPORTANT",
        "text-align:left;text-align:right",
        "text-align:right !important; text-align:left",
        ";;text-align:right;;",
    ] {
        assert_eq!(cell(style), "{aligns=right}\n| a |\n", "{style}");
    }
}

#[test]
fn a_mixed_style_keeps_its_other_declarations() {
    for (style, row) in [
        ("text-align:right; color:red", "|{style=color:red} a |"),
        ("color:red;text-align:right", "|{style=color:red} a |"),
        (
            "color: red ; TEXT-ALIGN:RIGHT; font-weight:bold",
            "|{style=\"color: red; font-weight:bold\"} a |",
        ),
        ("text-align:right; foo", "|{style=foo} a |"),
    ] {
        assert_eq!(cell(style), format!("{{aligns=right}}\n{row}\n"), "{style}");
    }
}

#[test]
fn a_value_outside_the_set_keeps_the_style_as_written() {
    assert_eq!(
        cell("text-align: justify"),
        "|{style=\"text-align: justify\"} a |\n"
    );
    assert_eq!(
        cell("text-align: justify; color:red"),
        "|{style=\"text-align: justify; color:red\"} a |\n"
    );
    assert_eq!(
        cell("text-align:right; text-align:justify"),
        "|{style=\"text-align:right; text-align:justify\"} a |\n"
    );
}

#[test]
fn vertical_align_is_read_on_its_own_axis() {
    assert_eq!(cell("vertical-align:BOTTOM"), "{valigns=bottom}\n| a |\n");
    assert_eq!(
        cell("text-align:center; vertical-align:sub"),
        "{aligns=center}\n|{style=vertical-align:sub} a |\n"
    );
    assert_eq!(
        cell("text-align: right; vertical-align: top;"),
        "{aligns=right valigns=top}\n| a |\n"
    );
}

#[test]
fn the_declaration_wins_over_the_align_attribute() {
    assert_eq!(
        imported("<table><tr><td align=\"left\" style=\"text-align:right\">a</td></tr></table>"),
        (
            "{aligns=right}\n| a |\n".to_owned(),
            vec!["import-attribute-dropped".to_owned()]
        )
    );
}

#[test]
fn the_style_keeps_its_place_among_the_keys() {
    let (source, _) = imported(
        "<table><tr><td data-a=\"1\" style=\"color:red;text-align:right\" data-b=\"2\">a</td></tr></table>",
    );
    assert_eq!(
        source,
        "{aligns=right}\n|{data-a=1 style=color:red data-b=2} a |\n"
    );
}

#[test]
fn the_markdown_export_keeps_a_markdown_it_alignment() {
    let (source, _) = imported(
        "<table><thead><tr><th style=\"text-align:right\">b</th></tr></thead><tbody><tr><td style=\"text-align:right\">1</td></tr></tbody></table>",
    );
    assert_eq!(source, "|={>} b |\n| 1 |\n");
    let tree = api::parse(&source, &ParseOptions::default()).expect("valid test data");
    let markdown = export::to_markdown(&tree, &ExportOptions::default())
        .expect("valid test data")
        .output;
    assert_eq!(markdown, "| b |\n| ---: |\n| 1 |\n");
}

#[test]
fn a_line_break_is_normalized_only_where_the_kept_style_holds_it() {
    assert_eq!(
        imported("<table><tr><td style=\"text-align:right; color:\nred\">a</td></tr></table>"),
        (
            "{aligns=right}\n|{style=\"color: red\"} a |\n".to_owned(),
            vec!["import-whitespace-normalized".to_owned()]
        )
    );
    assert_eq!(
        imported("<table><tr><td style=\"text-align:\nright; color:red\">a</td></tr></table>"),
        (
            "{aligns=right}\n|{style=color:red} a |\n".to_owned(),
            Vec::new()
        )
    );
}
