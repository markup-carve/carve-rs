use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn an_image_after_an_empty_reference_is_a_separate_block() {
    assert_eq!(
        source("[t][r]\n\n[direct](v)\n\n[r]:\n  ![a c\n  ![b](x)](y)\n"),
        "[t]()\n\n[direct](v)\n\n![a c\nb](y)\n"
    );
}

/// carve#7495: the space after `![a` is dropped, so the line is one destination token.
#[test]
fn a_one_token_line_that_ends_in_a_space_is_the_destination() {
    assert_eq!(
        source("[t][r]\n\n[direct](v)\n\n[r]:\n  ![a \n  ![b](x)](y)\n"),
        "[t](![a![b](x)](y))\n\n[direct](v)\n"
    );
}
