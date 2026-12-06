//! C2-M-009 and carve#7550: only heading ID carriers are accepted on a section.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn unsupported_section_carriers_report_across_heading_contexts() {
    let carve = Carve::new();
    let carriers = [
        "data-carve-tight",
        "data-carve-loose",
        "data-carve-raw",
        "data-carve-div",
        "data-carve-line-block",
    ];
    let wrappers = [
        ("", ""),
        ("<div>", "</div>"),
        ("<article>", "</article>"),
        ("<blockquote>", "</blockquote>"),
        ("<section>", "</section>"),
    ];
    let siblings = ["", "<p>a</p>", "<p>b</p>", "<hr>"];
    for carrier in carriers {
        for level in 1..=5 {
            for (open, close) in wrappers {
                for sibling in siblings {
                    for after in ["", "<p>tail</p>"] {
                        let html = format!(
                            "{open}<section id=a class=b {carrier}><h{level}>T</h{level}>{sibling}</section>{after}{close}"
                        );
                        let imported = carve
                            .import_from(
                                &html,
                                ImportFormat::Html,
                                &ImportOptions::default(),
                                &LossOptions::default(),
                            )
                            .expect("section imports");
                        let ignored = imported
                            .diagnostics
                            .iter()
                            .filter(|d| d.code == "import-carrier-ignored")
                            .count();
                        let dropped = imported
                            .diagnostics
                            .iter()
                            .filter(|d| d.code == "import-attribute-dropped")
                            .count();
                        assert_eq!((ignored, dropped), (1, 1), "{html}");
                    }
                }
            }
        }
    }
}

#[test]
fn section_heading_id_carriers_are_accepted() {
    let carve = Carve::new();
    for carrier in ["data-carve-generated-id", "data-carve-explicit-id"] {
        let html = format!("<section id=a {carrier}><h1>T</h1></section>");
        let imported = carve
            .import_from(
                &html,
                ImportFormat::Html,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .expect("section imports");
        assert!(
            !imported
                .diagnostics
                .iter()
                .any(|d| d.code == "import-carrier-ignored"),
            "{html}"
        );
    }
}

#[test]
fn source_carrier_is_removed_without_loss_in_a_thousand_section_contexts() {
    let carve = Carve::new();
    let wrappers = [
        ("", ""),
        ("<div>", "</div>"),
        ("<article>", "</article>"),
        ("<blockquote>", "</blockquote>"),
        ("<main>", "</main>"),
    ];
    let siblings = ["", "<p>a</p>", "<p>b</p>", "<hr>", "<p>tail</p>"];
    let values = ["3:1", "0", "1:9", "x", "", "  ", "a:b", "9:99"];
    for level in 1..=5 {
        for (open, close) in wrappers {
            for sibling in siblings {
                for value in values {
                    let html = format!(
                        "{open}<section data-carve-src=\"{value}\" id=t><h{level}>T</h{level}>{sibling}</section>{close}"
                    );
                    let imported = carve
                        .import_from(
                            &html,
                            ImportFormat::Html,
                            &ImportOptions::default(),
                            &LossOptions::default(),
                        )
                        .expect("section imports");
                    assert!(
                        !imported
                            .diagnostics
                            .iter()
                            .any(|d| d.code == "import-carrier-ignored"),
                        "{html}"
                    );
                }
            }
        }
    }
}
