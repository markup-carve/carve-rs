//! C2-M-091 note keys and the 200 level nesting refusal of Markdown import.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(input: &str, format: ImportFormat) -> Result<String, carve::api::Error> {
    Carve::new()
        .import_from(
            input,
            format,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .map(|imported| imported.source)
}

#[test]
fn an_unspellable_note_key_takes_its_number_and_a_link_keeps_its_label() {
    let input = "n[^a\u{a0}%%] [l][a\u{a0}%%]\n\n[^a\u{a0}%%]: x\n\n[a\u{a0}%%]: /u\n";
    let source = import(input, ImportFormat::Gfm).unwrap();
    assert_eq!(source, "n[^1] [l](/u)\n\n[^1]: x\n");
}

#[test]
fn list_nesting_refuses_only_past_two_hundred_levels() {
    for format in [ImportFormat::Gfm, ImportFormat::Markdown] {
        let fits = format!("{}a\n", "- ".repeat(100));
        assert!(import(&fits, format).is_ok(), "100 lists fit");
        let deep = format!("{}a\n", "- ".repeat(101));
        let refused = import(&deep, format).unwrap_err();
        assert_eq!(refused.category(), "import-input-invalid");
    }
}

#[test]
fn a_gfm_quote_past_the_limit_stays_text() {
    let input = format!("{}a\n", ">".repeat(201));
    assert!(import(&input, ImportFormat::Gfm).is_ok());
    let refused = import(&input, ImportFormat::Markdown).unwrap_err();
    assert_eq!(refused.category(), "import-input-invalid");
}

#[test]
fn list_nesting_continued_on_a_later_line_counts_too() {
    for (first, second) in [(49, 52), (50, 51), (60, 41)] {
        let deep = format!(
            "{}a\n{}{}b\n",
            "- ".repeat(first),
            "  ".repeat(first),
            "- ".repeat(second)
        );
        let refused = import(&deep, ImportFormat::Gfm).unwrap_err();
        assert_eq!(
            refused.category(),
            "import-input-invalid",
            "{first}+{second}"
        );
        let fits = format!(
            "{}a\n{}{}b\n",
            "- ".repeat(first),
            "  ".repeat(first),
            "- ".repeat(100 - first)
        );
        assert!(
            import(&fits, ImportFormat::Gfm).is_ok(),
            "{first}+{}",
            100 - first
        );
    }
}
