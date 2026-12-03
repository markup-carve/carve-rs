//! carve#7454: an HTML span keeps its edge whitespace at a block edge.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn html(input: &str) -> (String, Vec<String>) {
    let result = Carve::new()
        .import_from(
            input,
            ImportFormat::Html,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    let codes = result
        .diagnostics
        .iter()
        .map(|e| e.code.to_string())
        .collect();
    (result.source, codes)
}

#[test]
fn a_span_keeps_its_edges_in_every_block() {
    for (input, source) in [
        ("<p><span class=\"c\"> a</span></p>", "[ a]{.c}\n"),
        ("<p>x <span class=\"c\">a </span></p>", "x [a ]{.c}\n"),
        (
            "<p><span class=\"c\">a <em>b </em></span></p>",
            "[a {/b /}]{.c}\n",
        ),
        ("<h1><span class=\"c\"> a</span></h1>", "= [ a]{.c}\n"),
        (
            "<ul><li><span class=\"c\"> a </span></li></ul>",
            "- [ a ]{.c}\n",
        ),
        (
            "<table><tr><td><span class=\"c\"> a </span></td></tr></table>",
            "| [ a ]{.c} |\n",
        ),
    ] {
        assert_eq!(html(input), (source.to_string(), vec![]), "{input}");
    }
}

#[test]
fn the_block_edge_and_a_denied_image_are_still_trimmed() {
    assert_eq!(html("<p> <span class=\"c\"> a</span> </p>").0, "[ a]{.c}\n");
    let image =
        "<p><span class=\"c\"><img src=\"javascript:x\" alt=\"\na\" title=\"t\"></span></p>";
    assert_eq!(html(image).0, "[[a]{title=t}]{.c}\n");
}

#[test]
fn a_break_at_a_span_edge_stays_as_in_emphasis() {
    for text in ["a<br>", "\na", "a\n"] {
        let span = html(&format!("<p><span class=\"c\">{text}</span></p>"));
        let em = html(&format!("<p><em>{text}</em></p>"));
        assert_eq!(span.0, em.0.replace("{/", "[").replace("/}", "]{.c}"));
        assert_eq!(span.1, em.1);
    }
}
