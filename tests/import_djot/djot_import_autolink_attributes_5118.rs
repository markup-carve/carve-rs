//! carve-rs#5118: attributes on a Djot autolink reach its link element.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

#[test]
fn autolink_class_survives_the_html_bridge() {
    let host = Carve::new();
    let result = host
        .import_from(
            "<http://x.y>{.c}\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "[http://x.y](http://x.y){.c}\n");
    assert_eq!(
        host.render_tree(&result.tree, &Options::default()).unwrap(),
        "<p><a href=\"http://x.y\" class=\"c\">http://x.y</a></p>"
    );
}

#[test]
fn multiline_autolink_attributes_resume_on_the_next_line() {
    let result = Carve::new()
        .import_from(
            "<http://x.y>{.c\n#id}\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "[http://x.y](http://x.y){#id .c}\n");
}
