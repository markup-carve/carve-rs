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
    assert_eq!(
        imported("![x](u){data-carve-djot-alt-carrier=own}"),
        "![x](u){data-carve-djot-alt-carrier=own}\n"
    );
    let result = imported("![x](u){data-carve-djot-alt=other alt=custom}");
    assert!(result.contains("data-carve-djot-alt=other"), "{result}");
    assert!(result.contains("alt=custom"), "{result}");
    let result = imported("![x](u){data-carve-djot-alt-carrier=other alt=custom}");
    assert!(
        result.contains("data-carve-djot-alt-carrier=other"),
        "{result}"
    );
    assert!(result.contains("alt=custom"), "{result}");
    let result = imported("![x](u){DATA-CARVE-DJOT-ALT-CARRIER=other alt=custom}");
    assert!(
        result.contains("data-carve-djot-alt-carrier=other"),
        "{result}"
    );
    assert!(result.contains("alt=custom"), "{result}");
}

#[test]
fn html_image_attribute_with_carrier_name_remains_authored() {
    let result = Carve::new()
        .import_from(
            "<img src=\"u\" alt=\"visible\" data-carve-djot-alt-carrier=\"x\">",
            ImportFormat::Html,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("HTML import succeeds")
        .source;
    assert!(result.contains("data-carve-djot-alt-carrier=x"), "{result}");
    assert!(result.contains("![visible](u)"), "{result}");
}

#[test]
fn authored_alt_carrier_is_not_reported_as_dropped() {
    let result = Carve::new()
        .import_from(
            "![x](u){alt=custom}",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    assert_eq!(result.source, "![x](u){alt=custom}\n");
    assert!(
        result
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "import-attribute-dropped"),
        "{:?}",
        result.diagnostics
    );
}
