use carve::api::{self, ParseOptions, RenderOptions, json::call};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};

fn markdown(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn table_shaped_paragraph_text_stays_a_paragraph() {
    for (source, expected) in [
        ("\\| a \\|", "\\| a |\n"),
        ("\\| a \\|\nnext", "\\| a |\nnext\n"),
        ("plain\n\\| a \\|", "plain\n\\| a |\n"),
        ("\\| a \\|\n\\| \\-\\-\\- \\|", "\\| a |\n\\| --- |\n"),
        ("a \\| b\n\\-\\-\\-\\|\\-\\-\\-", "a | b\n---\\|---\n"),
        ("a\n\\:-:", "a\n\\:-:\n"),
        ("a\n\\-\\-\\-\\|", "a\n---\\|\n"),
        (
            "\\| a \\| b\n\\| \\-\\-\\- \\| \\-\\-\\- \\|",
            "\\| a | b\n\\| --- | --- |\n",
        ),
    ] {
        let output = markdown(source);
        assert_eq!(output, expected, "{source:?}");
        let response: Value = serde_json::from_str(&call(
            &json!({"call": "importDocument", "from": "gfm", "source": output}).to_string(),
        ))
        .unwrap();
        let imported = response["ok"]["source"].as_str().unwrap();
        assert_eq!(
            api::render(imported, &RenderOptions::default()).unwrap(),
            api::render(source, &RenderOptions::default()).unwrap(),
            "{source:?}"
        );
    }
}

#[test]
fn raw_html_block_escapes_markdown() {
    assert_eq!(
        markdown("```=html\n<p>\n# x\n- y\n</p>\n```"),
        "&lt;p&gt;\n\\# x\n\\- y\n&lt;/p&gt;\n"
    );
}

#[test]
fn raw_html_escapes_rules_pipes_and_emphasis() {
    assert_eq!(
        markdown("```=html\n***\n| a |\n*x*\n```"),
        "\\*\\*\\*\n\\| a |\n\\*x\\*\n"
    );
    assert_eq!(
        markdown("```=html\na | b\n---|---\n```"),
        "a | b\n---\\|---\n"
    );
}

#[test]
fn raw_html_escapes_lone_leading_pipes() {
    assert_eq!(markdown("```=html\n| only\n```"), "\\| only\n");
    assert_eq!(markdown("```=html\na\n\n| only\n```"), "a\n\n\\| only\n");
    assert_eq!(markdown("```=html\na\n| only\n```"), "a\n\\| only\n");
}

#[test]
fn raw_html_escapes_lone_markers_after_blank_lines() {
    assert_eq!(markdown("```=html\na\n\n+\nb\n```"), "a\n\n\\+\nb\n");
    assert_eq!(markdown("```=html\na\n \t\n+\n```"), "a\n\n\\+\n");
}

#[test]
fn inline_raw_html_escapes_emphasis() {
    assert_eq!(markdown("a `*x*`{=html} b"), "a \\*x\\* b\n");
    assert_eq!(markdown("a `_x_`{=html} b"), "a \\_x\\_ b\n");
}

#[test]
fn raw_html_block_inside_task_item() {
    assert_eq!(
        markdown("- [ ] task\n\n  ```=html\n  <p>\n  # x\n  - y\n  </p>\n  ```"),
        "- [ ] task\n\n  &lt;p&gt;\n  \\# x\n  \\- y\n  &lt;/p&gt;\n"
    );
}

#[test]
fn four_space_raw_line_does_not_open_code_block() {
    assert_eq!(markdown("```=html\n    indented\n```"), "indented\n");
}
