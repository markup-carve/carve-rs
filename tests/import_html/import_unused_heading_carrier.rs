//! C2-M-009: an unused heading-only carrier is a reported import loss.
use carve::api::{self, ImportOptions};

#[test]
fn a_generated_heading_id_on_a_paragraph_is_reported() {
    let html = "<p data-carve-generated-id id=\"a\">x</p>";
    let result = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    assert_eq!(result.source, "{#a}\nx\n");
    assert!(result.diagnostics.iter().any(|entry| {
        entry.code.as_str() == "import-carrier-ignored"
            && entry.message.contains("data-carve-generated-id")
    }));
}

#[test]
fn heading_carriers_that_are_consumed_are_not_reported() {
    for html in [
        "<h1 data-carve-generated-id id='a'>T</h1>",
        "<h1 data-carve-explicit-id id='a'>T</h1>",
        "<section data-carve-generated-id id='a'><h1>T</h1></section>",
    ] {
        let result = api::import_document(html, &ImportOptions::default()).expect("HTML import");
        assert!(
            result
                .diagnostics
                .iter()
                .all(|entry| entry.code.as_str() != "import-carrier-ignored"),
            "{html}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn headingless_section_keeps_one_existing_ignored_carrier_report() {
    let html = "<section data-carve-generated-id id='a'><p>x</p></section>";
    let result = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let count = result
        .diagnostics
        .iter()
        .filter(|entry| {
            entry.code.as_str() == "import-carrier-ignored"
                && entry.message.contains("data-carve-generated-id")
        })
        .count();
    assert_eq!(count, 1, "{:?}", result.diagnostics);
}

#[test]
fn unused_heading_carriers_are_reported_in_one_thousand_contexts() {
    let mut count = 0;
    for tag in ["p", "div", "span", "em"] {
        for wrapper in ["div", "blockquote", "section", "article", "aside"] {
            for sibling in [
                "",
                "<p>before</p>",
                "<p>after</p>",
                "<hr>",
                "<p>before</p><p>after</p>",
            ] {
                for n in 0..10 {
                    let html = format!(
                        "<{wrapper}>{sibling}<{tag} data-carve-generated-id id='id{n}'>x</{tag}></{wrapper}>"
                    );
                    let result = api::import_document(&html, &ImportOptions::default())
                        .expect("HTML import");
                    let losses = result
                        .diagnostics
                        .iter()
                        .filter(|entry| {
                            entry.code.as_str() == "import-carrier-ignored"
                                && entry.message.contains("data-carve-generated-id")
                        })
                        .count();
                    assert_eq!(losses, 1, "{html}");
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 1_000);
}
