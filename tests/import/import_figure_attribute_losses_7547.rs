//! C2-M-043 and carve#7547: report each replaced figure attribute once.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};
use std::fmt::Write;

#[test]
fn each_replaced_figure_attribute_has_its_own_loss() {
    let carve = Carve::new();
    let wrappers = [
        ("", ""),
        ("<div>", "</div>"),
        ("<section>", "</section>"),
        ("<blockquote>", "</blockquote>"),
    ];
    let siblings = [
        ("", ""),
        ("<p>before</p>", ""),
        ("", "<p>after</p>"),
        ("<p>before</p>", "<p>after</p>"),
    ];
    let names = ["id", "lang", "dir", "title"];
    for (open, close) in wrappers {
        for (before, after) in siblings {
            for mask in 0u32..16 {
                for variant in 0..4 {
                    let mut outer = String::new();
                    let mut inner = String::new();
                    for (bit, name) in names.iter().enumerate() {
                        if mask & (1 << bit) != 0 {
                            let (before, after) = match *name {
                                "lang" => ("fr".to_string(), "de".to_string()),
                                "dir" => ("ltr".to_string(), "rtl".to_string()),
                                _ => (format!("outer{variant}"), format!("inner{variant}")),
                            };
                            write!(&mut outer, " {name}=\"{before}\"").expect("String write");
                            write!(&mut inner, " {name}=\"{after}\"").expect("String write");
                        }
                    }
                    let html = format!(
                        "{open}{before}<figure{outer}><blockquote{inner}><p>x</p></blockquote><figcaption>c</figcaption></figure>{after}{close}"
                    );
                    let imported = carve
                        .import_from(
                            &html,
                            ImportFormat::Html,
                            &ImportOptions::default(),
                            &LossOptions::default(),
                        )
                        .expect("figure imports");
                    let count = imported
                        .diagnostics
                        .iter()
                        .filter(|d| d.code == "import-attribute-dropped")
                        .count();
                    assert_eq!(count, mask.count_ones() as usize, "{html}");
                }
            }
        }
    }
}

#[test]
fn figure_loss_count_covers_table_and_image_blocks() {
    let carve = Carve::new();
    let blocks = [
        "<table lang=de title=b><tr><td>x</td></tr></table>",
        "<p lang=de title=b><img src=i alt=x></p>",
    ];
    for block in blocks {
        let html = format!("<figure lang=fr title=a>{block}<figcaption>c</figcaption></figure>");
        let imported = carve
            .import_from(
                &html,
                ImportFormat::Html,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .expect("figure imports");
        let count = imported
            .diagnostics
            .iter()
            .filter(|d| d.code == "import-attribute-dropped")
            .count();
        assert_eq!(count, 2, "{html}");
    }
}

#[test]
fn figure_without_caption_reports_each_replaced_attribute() {
    let carve = Carve::new();
    for caption in ["", "<figcaption>c</figcaption>"] {
        let html = format!(
            "<figure id=outer lang=fr class=wide><blockquote id=inner lang=de class=panel><p>x</p></blockquote>{caption}</figure>"
        );
        let imported = carve
            .import_from(
                &html,
                ImportFormat::Html,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .expect("figure imports");
        let count = imported
            .diagnostics
            .iter()
            .filter(|d| d.code == "import-attribute-dropped")
            .count();
        assert_eq!(count, 2, "{html}");
    }
}
