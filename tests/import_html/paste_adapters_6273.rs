use carve::api::{ImportAdapter, ImportOptions, import_document};

fn read(input: &str, adapter: ImportAdapter) -> String {
    let mut options = ImportOptions::default();
    options.adapter = adapter;
    import_document(input, &options)
        .expect("HTML import")
        .source
}

#[test]
fn word_lists_drop_generated_markers() {
    let input = "<p class=MsoListParagraph style='mso-list:l0 level1 lfo1'><span style='mso-list:Ignore'>1.</span>One</p><p class=MsoListParagraph style='mso-list:l0 level1 lfo1'><span style='mso-list:Ignore'>2.</span>Two</p>";
    let got = read(input, ImportAdapter::Word);
    assert!(got.contains("One") && got.contains("Two"), "{got}");
    assert!(!got.contains("mso-list") && !got.contains("Mso"), "{got}");
    assert!(got.lines().any(|line| line.starts_with(". ")), "{got}");
    assert!(got.lines().any(|line| line.starts_with(". ")), "{got}");
}

#[test]
fn docs_wrapper_and_styles() {
    let input = "<b id=docs-internal-guid-x style='font-weight:normal'><span style='font-weight:700'>Bold</span> plain <span style='font-style:italic'>Italic</span></b>";
    let got = read(input, ImportAdapter::GoogleDocs);
    assert!(got.contains("*Bold*") && got.contains("/Italic/"), "{got}");
    assert!(!got.contains("*plain"), "{got}");
}

#[test]
fn word_generated_variants() {
    for at in 0..1000 {
        let level = 1 + at % 3;
        let roman = at % 6 == 5;
        let marker = ["1.", "·", "A.", "(1)", "AA.", "V."][at % 6];
        let sibling = if at % 5 == 0 { "<p>Before</p>" } else { "" };
        let tag = if at % 10 == 0 { "h3" } else { "p" };
        let item = |mark: &str, word: &str| {
            format!(
                "<{tag} class=MsoListParagraph style=\"mso-list:l{} level{level} lfo1\"><span style=\"mso-list:Ignore\">{mark}</span><b>{word}</b></{tag}>",
                at % 7
            )
        };
        let html = format!(
            "{sibling}{}{}",
            item(marker, &format!("Item {at}")),
            if roman {
                item("VI.", &format!("Second {at}"))
            } else {
                String::new()
            }
        );
        let result = read(&html, ImportAdapter::Word);
        assert!(
            result.contains(&format!("Item {at}")),
            "variant {at}: {result}"
        );
        assert!(
            !result.contains("mso-list") && !result.contains('·'),
            "variant {at}: {result}"
        );
        assert!(result.contains("*Item"), "variant {at}: {result}");
        if roman {
            assert!(
                result.contains("{start=5}") && result.contains(&format!("Second {at}")),
                "variant {at}: {result}"
            );
        }
    }
}

#[test]
fn docs_generated_variants() {
    for at in 0..1000 {
        let container = ["p", "div", "blockquote"][at % 3];
        let weight = ["600", "700", "900", "bold"][at % 4];
        let repeated_weight = if at % 5 == 0 { "font-weight:400;" } else { "" };
        let repeated_style = if at % 7 == 0 {
            "font-style:normal;"
        } else {
            ""
        };
        let html = format!(
            "<{container}><b id=\"docs-internal-guid-{at}\" style=\"font-weight:normal\"><span style=\"{repeated_weight}font-weight:{weight}\">Bold{at}</span> plain{at} <span style=\"{repeated_style}font-style:italic\">Italic{at}</span></b></{container}>"
        );
        let result = read(&html, ImportAdapter::GoogleDocs);
        assert!(
            result.contains(&format!("*Bold{at}*")),
            "variant {at}: {result}"
        );
        assert!(
            result.contains(&format!("/Italic{at}/")),
            "variant {at}: {result}"
        );
        assert!(
            !result.contains(&format!("*plain{at}")),
            "variant {at}: {result}"
        );
    }
}

#[test]
fn mixed_word_markers_do_not_panic() {
    for marker in ["A1.", "1a."] {
        let input = format!(
            "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">{marker}</span>Text</p>"
        );
        let got = read(&input, ImportAdapter::Word);
        assert!(got.contains("Text"), "{marker}: {got}");
    }
}
