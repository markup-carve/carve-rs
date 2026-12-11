use carve::api::{self, Carve, FormatOptions, ParseOptions, RenderOptions, WriteOptions};
use carve::export::ExportOptions;

#[test]
fn normalize_is_a_format_setting() {
    let source = "1. a\n2. b\n";
    let mut format = FormatOptions::default();
    format.normalize = true;
    assert_eq!(Carve::new().format(source, &format).unwrap(), ". a\n. b\n");

    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let write = Carve::new().write(&tree, &WriteOptions::default()).unwrap();
    assert_eq!(write, ". a\n. b\n");
}

#[test]
fn target_options_refuse_a_different_stage() {
    let tree = api::parse("= H\n", &ParseOptions::default()).unwrap();
    let mut write = WriteOptions::default();
    write.align_tables = true;
    let host = Carve::new();
    assert!(
        host.write_to("html", &tree, &WriteOptions::default())
            .is_err()
    );
    assert!(
        host.write_to("plain", &tree, &WriteOptions::default())
            .is_err()
    );
    assert!(host.write_to("html", &tree, &write).is_err());
    assert!(host.write_to("plain", &tree, &write).is_err());
    assert!(
        host.write_to("carve", &tree, &RenderOptions::default())
            .is_err()
    );
    assert!(
        host.write_to("html", &tree, &ExportOptions::default())
            .is_err()
    );
}
