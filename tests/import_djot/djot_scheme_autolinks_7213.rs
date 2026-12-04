use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn imported(input: &str) -> (String, String) {
    let host = Carve::new();
    let result = host
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    let html = host.render_tree(&result.tree, &Options::default()).unwrap();
    (result.source, html)
}

#[test]
fn explicit_scheme_keeps_its_destination_and_autolink_form() {
    for address in [
        "mailto:x@y",
        "http://u@x/y",
        "https://u@x/y",
        "tel:a@b",
        "foo:a@b",
    ] {
        let link = format!("<{address}>");
        for input in [
            link.clone(),
            format!("before {link} after"),
            format!("> {link}"),
            format!("- {link}"),
            format!("| {link} |"),
        ] {
            let (source, html) = imported(&input);
            assert!(source.contains(&link), "{input}: {source}");
            assert!(
                html.contains(&format!("href=\"{address}\"")),
                "{input}: {html}"
            );
        }
    }
}

#[test]
fn email_without_scheme_and_unspellable_autolink_remain_links() {
    let (source, html) = imported("<x@y>");
    assert_eq!(source, "[x@y](mailto:x@y)\n");
    assert_eq!(html, "<p><a href=\"mailto:x@y\">x@y</a></p>");

    let (source, html) = imported("<mailto:a^b@c>");
    assert_eq!(source, "[mailto:a^b@c](mailto:a^b@c)\n");
    assert_eq!(html, "<p><a href=\"mailto:a^b@c\">mailto:a^b@c</a></p>");
}
