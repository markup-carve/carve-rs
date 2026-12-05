//! carve#7341: a form carrier on a reference whose text folds to an empty key
//! is ignored (C2-H-186); the reference imports in full form.

use carve::api::{self, ImportOptions};

fn import(html: &str) -> (String, Vec<String>, Vec<String>) {
    let got = api::import_document(html, &ImportOptions::default()).expect("import");
    let codes = got.diagnostics.iter().map(|d| d.code.to_string()).collect();
    let messages = got.diagnostics.iter().map(|d| d.message.clone()).collect();
    (got.source, codes, messages)
}

#[test]
fn empty_link_with_a_form_carrier_imports_as_full_reference() {
    for form in ["collapsed", "shortcut"] {
        let (source, codes, messages) = import(&format!(
            "<p>a <a data-carve-ref=\"u\" data-carve-ref-{form} href=\"/u\"></a> b</p>"
        ));
        assert_eq!(source, "a [][u] b\n\n[u]: /u\n");
        assert_eq!(codes, ["import-carrier-ignored"]);
        assert!(messages[0].contains(&format!("data-carve-ref-{form}")));
    }
}

#[test]
fn whitespace_link_with_a_form_carrier_imports_as_full_reference() {
    for form in ["collapsed", "shortcut"] {
        let (source, _, _) = import(&format!(
            "<ul><li><a data-carve-ref=\"u\" data-carve-ref-{form} href=\"/u\"> </a></li></ul>"
        ));
        assert_eq!(source, "- [ ][u]\n\n[u]: /u\n");
    }
}

#[test]
fn image_with_an_empty_alt_and_a_form_carrier_imports_as_full_reference() {
    for form in ["collapsed", "shortcut"] {
        let (source, codes, _) = import(&format!(
            "<p>a <img data-carve-ref=\"u\" data-carve-ref-{form} src=\"/u\" alt=\"\"> b</p>"
        ));
        assert_eq!(source, "a ![][u] b\n\n[u]: /u\n");
        assert_eq!(codes, ["import-carrier-ignored"]);
    }
}

#[test]
fn keeps_the_form_of_a_reference_whose_text_spells_its_label() {
    let cases = [
        (
            "<p><a data-carve-ref=\"u\" data-carve-ref-collapsed href=\"/u\">u</a></p>",
            "[u][]\n\n[u]: /u\n",
        ),
        (
            "<p><a data-carve-ref=\"u\" data-carve-ref-shortcut href=\"/u\">u</a></p>",
            "[u]\n\n[u]: /u\n",
        ),
        (
            "<p><img data-carve-ref=\"u\" data-carve-ref-shortcut src=\"/u\" alt=\"u\"></p>",
            "![u]\n\n[u]: /u\n",
        ),
    ];
    for (html, want) in cases {
        assert_eq!(import(html).0, want);
    }
}
