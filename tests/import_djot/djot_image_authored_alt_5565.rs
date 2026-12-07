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
fn authored_alt_keeps_the_image_description() {
    assert_eq!(imported("![x](/u){alt=custom}"), "![x](/u){alt=custom}\n");
    assert_eq!(imported("![x][]{alt=\"custom\"}"), "![x][]{alt=custom}\n");
    assert_eq!(
        imported("![x][missing]{data-carve-djot-alt=own}"),
        "![x][missing]{data-carve-djot-alt=own}\n"
    );
}
