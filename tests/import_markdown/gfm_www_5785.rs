use carve::api::{Carve, ImportFormat, ImportOptions};

fn import(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("import")
        .source
}

#[test]
fn uppercase_www_hosts_follow_the_same_rule_as_lowercase() {
    assert_eq!(
        import("WWW.example.com"),
        "[WWW.example.com](http://WWW.example.com)\n"
    );
    assert_eq!(import("a WWW.x/y_z"), "a [WWW.x/y_z](http://WWW.x/y_z)\n");
}
