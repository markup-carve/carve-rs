//! carve#7460: C2-W-012 and C2-M-014 keep the content of former blocks apart in inline content.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(html: &str) -> String {
    Carve::new()
        .import_from(
            html,
            ImportFormat::Html,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn a_caption_and_a_cell_keep_former_blocks_apart() {
    for (html, text) in [
        ("<ul><li>A</li><li>B</li></ul>", "A B"),
        (
            "<ul><li>A<ul><li>B</li><li>C</li></ul></li><li>D</li></ul>",
            "A B C D",
        ),
        ("<blockquote><p>A</p><p>B</p></blockquote>", "A B"),
        ("<div>A<p>B</p>C</div>", "A B C"),
        ("<dl><dt>A</dt><dd>B</dd></dl>", "A B"),
        (
            "<table><tr><td>A</td><td>B</td></tr><tr><td>C</td></tr></table>",
            "A B C",
        ),
        ("<ul><li><b>A</b></li><li><b>B</b></li></ul>", "*A* *B*"),
        ("<ul><li></li><li>B</li><li></li><li>C</li></ul>", "B C"),
        ("<div><hr><p>A</p><hr><p>B</p></div>", "A B"),
    ] {
        assert_eq!(
            source(&format!(
                "<figure><img src=i alt=x><figcaption>{html}</figcaption></figure>"
            )),
            format!("![x](i)\n^ {text}\n")
        );
        assert_eq!(
            source(&format!("<table><tr><td>{html}</td></tr></table>")),
            format!("| {text} |\n")
        );
    }
}

#[test]
fn a_table_caption_keeps_the_items_of_a_list_apart() {
    assert_eq!(
        source(
            "<table><caption>Legend<ul><li>A one</li><li>B two</li></ul></caption><tr><td>x</td></tr></table>"
        ),
        "| x |\n^ Legend A one B two\n"
    );
}

#[test]
fn folded_blocks_keep_a_space_between_their_spans() {
    for (html, expected) in [
        (
            "<dl><dt><p>A</p><p>B</p></dt><dd>x</dd></dl>",
            ":: [A]{} [B]{}\n: x\n",
        ),
        ("<h2>T<div>A</div>U</h2>", "== T [A]{} U\n"),
        ("<h2><p>A</p> <p>B</p></h2>", "== [A]{} [B]{}\n"),
        ("<h2>T<hr>U</h2>", "== T U\n"),
        ("<h2>T<br><p>B</p></h2>", "== T\\\n   [B]{}\n"),
        (
            "<h2><table><tr><td>A</td><td>B</td></tr></table></h2>",
            "== [[[[A]{} [B]{}]{}]{}]{}\n",
        ),
        (
            "<a href=u><div>A</div><div>B</div></a>",
            "[[A]{} [B]{}](u)\n",
        ),
        ("<a href=u>A<div> B</div></a>", "[A[ B]{}](u)\n"),
        ("<h2><em>A </em><p>B</p></h2>", "== {/A /}[B]{}\n"),
        ("<p>foo<meta itemprop=x>bar</p>", "foobar\n"),
        ("<p>a<b>b</b>c</p>", "a{*b*}c\n"),
    ] {
        assert_eq!(source(html), expected, "{html}");
    }
}

#[test]
fn a_braced_comment_between_blocks_stays() {
    let request = r#"{"call":"writeWithDiagnostics","tree":{"type":"document","astVersion":"2.0","children":[
        {"type":"paragraph","role":"image","children":[{"type":"image","src":"i","alt":"x"}],
        "caption":{"type":"caption","children":[{"type":"block_quote","children":[
            {"type":"paragraph","children":[{"type":"text","value":"A"}]},
            {"type":"comment","form":"braced","value":"k"},
            {"type":"paragraph","children":[{"type":"text","value":"B"}]}]}]}}]}}"#;
    let out = carve::api::json::call(request);
    assert!(out.contains(r"![x](i)\n^ A {% k %} B\n"), "{out}");
}
