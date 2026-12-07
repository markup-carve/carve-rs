use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds")
        .source
}

#[test]
fn heading_in_description_takes_lazy_line() {
    assert_eq!(imported(":\t# h\nfoo\n"), ":: %%\n: = h\n    foo\n");
}

#[test]
fn heading_in_ordered_item_takes_lazy_line_and_keeps_start() {
    assert_eq!(
        imported("i. # h\nlazy\nj. two\n"),
        "{start=9}\na. = h\n     lazy\nb. two\n"
    );
}
