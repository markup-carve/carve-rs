//! C2-M-069 reports the loss of mapped HTML attributes on dropped empty inlines.

use carve::api::{self, ImportOptions};

fn import(html: &str) -> (String, Vec<String>) {
    let got = api::import_document(html, &ImportOptions::default()).expect("import");
    (
        got.source,
        got.diagnostics
            .into_iter()
            .map(|d| d.code.to_string())
            .collect(),
    )
}

#[test]
fn a_mapped_attribute_lost_with_an_empty_inline_is_reported() {
    let tags = [
        "code", "em", "i", "strong", "b", "sup", "sub", "ins", "del", "s", "mark", "u",
    ];
    let attributes = ["lang=\"de\"", "dir=\"rtl\"", "dir=\"AUTO\""];
    for tag in tags {
        for attr in attributes {
            for (start, end, expected) in [
                ("<p>a", "b</p>", "ab\n"),
                ("<blockquote><p>a", "b</p></blockquote>", "> ab\n"),
                ("<ul><li>a", "b</li></ul>", "- ab\n"),
            ] {
                let html = format!("{start}<{tag} {attr}></{tag}>{end}");
                let (source, codes) = import(&html);
                assert_eq!(source, expected, "{html}");
                assert_eq!(codes, ["import-structure-repaired"], "{html}");
            }
        }
    }
}

#[test]
fn invalid_or_absent_mapped_attributes_do_not_add_a_drop_report() {
    for (attr, expected_codes) in [
        ("", Vec::<String>::new()),
        ("dir=\"sideways\"", vec!["import-attribute-dropped".into()]),
        ("lang=\"\"", Vec::new()),
    ] {
        let html = format!("<p>a<code {attr}></code>b</p>");
        let (source, codes) = import(&html);
        assert_eq!(source, "ab\n", "{html}");
        assert_eq!(codes, expected_codes, "{html}");
    }
}

#[test]
fn an_empty_span_with_lang_or_dir_is_kept() {
    for attr in ["lang=\"de\"", "dir=\"rtl\""] {
        let html = format!("<p>a<span {attr}></span>b</p>");
        let (source, codes) = import(&html);
        assert!(source.contains("[]"), "{html}: {source}");
        assert!(
            !codes.iter().any(|code| code == "import-structure-repaired"),
            "{html}: {codes:?}"
        );
    }
}
