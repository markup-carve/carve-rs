use carve::api::{ImportAdapter, ImportOptions, import_document};

fn docs(input: &str) -> String {
    let mut options = ImportOptions::default();
    options.adapter = ImportAdapter::GoogleDocs;
    import_document(input, &options)
        .expect("Google Docs HTML import")
        .source
}

#[test]
fn exact_style_transitions() {
    let cases = [
        (
            "<b id=\"docs-internal-guid-x\"><span style=\"font-weight:700\">bold <a href=\"/x\"><span style=\"font-weight:400\">plain</span></a></span></b>",
            "{*bold *}[plain](/x)\n",
        ),
        (
            "<b id=\"docs-internal-guid-x\"><span style=\"font-weight:700;font-style:italic\">bold <span style=\"font-weight:400;font-style:italic\">plain</span> bold</span></b>",
            "*{/bold /}*/plain/*{/ bold/}*\n",
        ),
        (
            "<b id=\"docs-internal-guid-x\"><span style=\"font-style:italic\">italic <span style=\"font-style:normal\">plain</span> italic</span></b>",
            "{/italic /}plain{/ italic/}\n",
        ),
        (
            "<strong><img src=\"x\" alt=\"foo\"></strong>",
            "*![foo](x)*\n",
        ),
        ("<span style=\"font-weight:700\"><p>A</p></span>", "*A*\n"),
        (
            "<table><tr><td><span style=\"font-weight:700\">A</span></td></tr></table>",
            "| *A* |\n",
        ),
        ("<strong id=\"x\">A</strong>", "*A*{#x}\n"),
        (
            "<span style=\"font:italic 16px Arial;font-style:normal\">A</span>",
            "[A]{style=\"font: italic 16px Arial; font-style: normal\"}\n",
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(docs(input), expected, "{input}");
    }
}

#[test]
fn social_carriers_keep_their_semantic_child() {
    for html in [
        "<span class=\"mention\"><strong>@bob</strong></span>",
        "<span class=\"tag\"><strong>#wow</strong></span>",
    ] {
        let generic =
            import_document(html, &ImportOptions::default()).expect("generic HTML import");
        let mut options = ImportOptions::default();
        options.adapter = ImportAdapter::GoogleDocs;
        let google_docs = import_document(html, &options).expect("Google Docs HTML import");
        assert_eq!(
            generic.tree.document(),
            google_docs.tree.document(),
            "{html}"
        );
    }
}

#[test]
fn thousand_inherited_style_variants() {
    let containers = ["p", "div", "blockquote"];
    let weights = ["normal", "400", "500"];
    let bold_weights = ["600", "700", "bold"];
    for at in 0..1000 {
        let container = containers[at % 3];
        let weight = weights[at % 3];
        let bold = bold_weights[at % 3];
        let inner = if at % 5 == 0 {
            format!(
                "<a href=\"/x\"><span style=\"font-weight:{weight}\">plain{at}</span> link{at}</a>"
            )
        } else if at % 3 == 0 {
            format!("<a href=\"/x\"><span style=\"font-weight:{weight}\">plain{at}</span></a>")
        } else {
            format!("<span style=\"font-weight:{weight};font-style:italic\">plain{at}</span>")
        };
        let sibling = if at % 2 == 0 { "<p>Before</p>" } else { "" };
        let html = format!(
            "{sibling}<{container}><b id=\"docs-internal-guid-{at}\"><span style=\"font-weight:{bold}\">bold{at} {inner} tail{at}</span></b></{container}>"
        );
        let result = docs(&html);
        assert!(
            result.contains(&format!("plain{at}")),
            "variant {at}: {result}"
        );
        assert!(
            result.contains(&format!("bold{at}")),
            "variant {at}: {result}"
        );
        assert!(
            result.contains(&format!("tail{at}")),
            "variant {at}: {result}"
        );
        assert!(!result.contains("font-weight"), "variant {at}: {result}");
        if at % 3 == 0 || at % 5 == 0 {
            assert_eq!(result.matches("(/x)").count(), 1, "variant {at}: {result}");
        }
    }
}

/// C2-M-102: only ASCII whitespace is trimmed around the value (CC-9800).
#[test]
fn a_no_break_space_is_part_of_the_weight() {
    for (weight, source) in [
        ("&nbsp;bold", "[b]{style=\"font-weight: \u{a0}bold\"}\n"),
        ("bold&nbsp;", "[b]{style=\"font-weight: bold\u{a0}\"}\n"),
        ("\u{2003}700", "[b]{style=\"font-weight: \u{2003}700\"}\n"),
        (" bold\t", "*b*\n"),
    ] {
        let html = format!("<p><span style=\"font-weight:{weight}\">b</span></p>");
        assert_eq!(docs(&html), source, "{weight}");
    }
}
