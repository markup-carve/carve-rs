//! C2-M-069: a math node with no content has no Carve spelling.

use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions};

fn html(input: &str) -> (String, Vec<String>) {
    let imported = api::import_document(input, &ImportOptions::default()).expect("HTML import");
    let codes = imported
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    (imported.source, codes)
}

#[test]
fn empty_math_spans_leave_siblings_and_containers_whole() {
    for (input, expected) in [
        (
            "<p>a</p><p><span class=\"math display\">\\[\\]</span></p><p>b</p>",
            "a\n\nb\n",
        ),
        ("<p>a<span class=\"math inline\">\\(\\)</span>b</p>", "ab\n"),
        (
            "<blockquote><p><span class=\"math display\">\\[\\]</span>x</p></blockquote>",
            "> x\n",
        ),
        (
            "<ul><li><span class=\"math inline\">\\(\\)</span>x</li></ul>",
            "- x\n",
        ),
    ] {
        let (source, codes) = html(input);
        assert_eq!(source, expected, "{input}");
        assert!(codes.is_empty(), "{input}: {codes:?}");
    }
}

#[test]
fn empty_mathml_annotation_is_dropped() {
    let input = "<p>a<math><semantics><annotation encoding=\"application/x-tex\"></annotation></semantics></math>b</p>";
    let (source, codes) = html(input);
    assert_eq!(source, "ab\n");
    assert!(codes.is_empty(), "{codes:?}");
}

#[test]
fn gfm_empty_dollar_math_does_not_refuse_import() {
    let imported = Carve::new()
        .import_from(
            "a\n\n$$\n$$\n\nb\n",
            ImportFormat::Gfm,
            &{
                let mut value = ImportOptions::default();
                value.math = true;
                value
            },
            &LossOptions::default(),
        )
        .expect("GFM import");
    assert_eq!(imported.source, "a\n\nb\n");
    assert!(
        imported
            .diagnostics
            .iter()
            .all(|d| d.channel == "import-assessment")
    );
}
