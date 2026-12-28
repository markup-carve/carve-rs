//! Escapes that touch are one text (C2-A-040), and what stands beside them reads as beside a single one.
use carve::api::{ParseOptions, RenderOptions, encode_tree, parse, render};
use serde_json::{Value, json};

fn html(source: &str) -> String {
    render(source, &RenderOptions::default()).expect("render")
}

fn texts(source: &str) -> Vec<(String, u64, u64)> {
    let tree = parse(source, &ParseOptions::default()).expect("parse");
    let tree: Value = serde_json::from_str(&encode_tree(&tree)).expect("a tree");
    let nodes = tree["children"][0]["children"].as_array().expect("nodes");
    let is_text = |node: &&Value| node["type"] == json!("text");
    let at = |node: &Value, key: &str| node["pos"][key].as_u64().expect("an offset");
    let texts = nodes.iter().filter(is_text).map(|node| {
        let value = node["value"].as_str().expect("a value").to_string();
        (value, at(node, "startOffset"), at(node, "endOffset"))
    });
    texts.collect()
}

#[test]
fn a_run_of_escapes_is_one_text_with_its_whole_range() {
    assert_eq!(texts(r"\*\*\*a"), [("***a".into(), 0, 7)]);
    assert_eq!(texts(r"a\:\:x[y]"), [("a::x[y]".into(), 0, 9)]);
    assert_eq!(texts(r"\\\*b* c"), [(r"\*b* c".into(), 0, 8)]);
    assert_eq!(
        texts("\\#\\\n\\#b"),
        [("#".into(), 0, 2), ("#b".into(), 4, 7)]
    );
    let run = "\\`".repeat(500);
    assert_eq!(texts(&run), [("`".repeat(500), 0, 1000)]);
}

#[test]
fn what_stands_beside_a_run_reads_as_before() {
    for (source, expected) in [
        (r"\*\ \_x", "<p>*&nbsp;_x</p>"),
        (r"\*\", "<p>*<br>\n</p>"),
        (r"\::x[y]", "<p>:<span class=\"ext-x\">y</span></p>"),
        (r"\*\::x[y]", "<p>*:<span class=\"ext-x\">y</span></p>"),
        (r#""\*\'""#, "<p>“*'”</p>"),
        (r"*\*\** c", "<p><strong>**</strong> c</p>"),
        (
            "\\*\\*HTML\\*\\*\n\n*[HTML]: h",
            "<p>**<abbr title=\"h\">HTML</abbr>**</p>",
        ),
    ] {
        assert_eq!(html(source), expected, "{source}");
    }
}
