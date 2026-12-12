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

#[test]
fn host_trails_are_trimmed_before_the_host_is_validated() {
    let cases = [
        ("www.a_", "[www.a](http://www.a)_\n"),
        ("www.a__", "[www.a](http://www.a)__\n"),
        ("_www.-_", "/[www.-](http://www.-)/\n"),
        ("www..", "[www](http://www)..\n"),
        ("www..a", "[www..a](http://www..a)\n"),
        ("www.a_b", "www.a_b\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(import(input), expected, "{input:?}");
    }
}

#[test]
fn escaped_and_referenced_host_text_is_scanned_from_the_source() {
    let cases = [
        ("www.\\@x.com", "[www.\\\\\\@x.com](http://www.\\@x.com)\n"),
        ("www.&amp;.", "[www](http://www).&.\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(import(input), expected, "{input:?}");
    }
}
