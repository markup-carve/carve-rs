//! carve#7135: a link or image that falls back to a span keeps its title,
//! an allowed longdesc and its language (C2-M-050, C2-M-051), ported from carve-js#5880.

use carve::api::{ImportOptions, import_document};

fn import(html: &str) -> (String, Vec<String>) {
    let got = import_document(html, &ImportOptions::default()).expect("HTML import");
    (
        got.source,
        got.diagnostics.iter().map(|d| d.code.to_string()).collect(),
    )
}

#[test]
fn fallback_span_keeps_title_longdesc_and_lang() {
    for (html, source) in [
        (
            r#"<p><a href="javascript:x" title="tip">t</a></p>"#,
            "[t]{title=tip}\n",
        ),
        (
            r#"<p><a class="c" href="javascript:x" title="tip" data-x="z">t</a></p>"#,
            "[t]{.c title=tip data-x=z}\n",
        ),
        (
            r#"<p><img src="javascript:x" alt="a" longdesc="https://e.com/d"></p>"#,
            "[a]{longdesc=https://e.com/d}\n",
        ),
        (
            r#"<p><a href="javascript:x" lang="de" title="tip">t</a></p>"#,
            "[t]{:de title=tip}\n",
        ),
    ] {
        assert_eq!(
            import(html),
            (
                source.to_string(),
                vec!["import-destination-denied".to_string()]
            ),
            "{html}"
        );
    }
}

#[test]
fn link_without_href_keeps_title() {
    assert_eq!(
        import(r#"<p><a title="tip">t</a></p>"#).0,
        "[t]{title=tip}\n"
    );
}

#[test]
fn denied_longdesc_is_not_kept() {
    let (source, _) =
        import(r#"<p><img src="javascript:x" alt="a" longdesc="javascript:d" title="tip"></p>"#);
    assert_eq!(source, "[a]{title=tip}\n");
}

#[test]
fn allowed_link_keeps_title_as_tooltip() {
    assert_eq!(
        import(r#"<p><a href="https://e.com/" title="tip">t</a></p>"#),
        ("[t](https://e.com/ \"tip\")\n".to_string(), Vec::new())
    );
}
