//! Escaped punctuation after a control byte remains part of a www autolink.

use carve::api::{self, ImportFormat, ImportOptions};

fn imported(input: &str) -> String {
    api::import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("GFM import")
        .source
}

#[test]
fn a_www_host_with_control_and_escaped_suffix_keeps_its_link() {
    for (input, expected) in [
        (
            "www.xy\u{7f}\\+\n",
            "[www.xy\u{7f}\\\\+](http://www.xy%7F\\+)\n",
        ),
        (
            "a www.xy\u{7f}\\+ b\n",
            "a [www.xy\u{7f}\\\\+](http://www.xy%7F\\+) b\n",
        ),
        (
            "> www.xy\u{7f}\\+\n",
            "> [www.xy\u{7f}\\\\+](http://www.xy%7F\\+)\n",
        ),
    ] {
        assert_eq!(imported(input), expected, "{input:?}");
    }
}

#[test]
fn an_entity_before_the_escaped_host_stays_decoded() {
    assert_eq!(
        imported("&amp; www.xy\u{7f}\\+\n"),
        "& [www.xy\u{7f}\\\\+](http://www.xy%7F\\+)\n"
    );
}

#[test]
fn an_escaped_ampersand_before_the_host_stays_literal() {
    assert_eq!(
        imported("\\&amp; www.xy\u{7f}\\+\n"),
        "&amp; [www.xy\u{7f}\\\\+](http://www.xy%7F\\+)\n"
    );
}

#[test]
fn an_escaped_entity_after_the_host_stays_literal() {
    let output = imported("www.foo\\&copy;\n");
    assert!(output.starts_with("[www.foo"));
    assert!(output.ends_with("&copy;\n"), "{output:?}");
}
