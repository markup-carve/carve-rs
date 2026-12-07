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
fn empty_attribute_lines_without_a_target_are_dropped() {
    for token in ["{#}", "{.}"] {
        let input = format!("::: box\n{token}\n:::\n\nnext\n");
        assert_eq!(imported(&input), "::: box\n\n:::\n\nnext\n");
    }
}
