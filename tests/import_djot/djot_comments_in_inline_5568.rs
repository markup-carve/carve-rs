use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(input: &str) -> carve::api::Imported {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds")
}

#[test]
fn comment_inside_emphasis_is_removed() {
    assert_eq!(imported("*{% x %} z*").source, "{* z*}\n");
    assert_eq!(imported("[{% x %} z](foo)").source, "[ z](foo)\n");
}

#[test]
fn comment_inside_highlight_does_not_add_an_empty_comment() {
    assert_eq!(imported("{={% x %} z=}").source, "{= z=}\n");
}

#[test]
fn wrapped_attribute_with_comment_reports_dropped_group() {
    let result = imported("{#a\n    b %}\n");
    assert_eq!(result.source, "\n");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "import-attribute-dropped")
    );
}
