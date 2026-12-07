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

#[test]
fn authored_attribute_named_like_the_bridge_carrier_is_preserved() {
    let result = imported("![x](u){data-carve-djot-alt=other alt=custom}");
    assert!(result.contains("data-carve-djot-alt=other"), "{result}");
    assert!(result.contains("alt=custom"), "{result}");
    let result = imported("![x](u){data-carve-djot-alt-carrier=other alt=custom}");
    assert!(
        result.contains("data-carve-djot-alt-carrier=other"),
        "{result}"
    );
    assert!(result.contains("alt=custom"), "{result}");
}
