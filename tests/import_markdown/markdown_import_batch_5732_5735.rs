//! Markdown and GFM import shapes from the carve-rs#5731 sweep: carve-rs#5732, #5733 and #5735. Each expected source
//! is the carve-js result.
use carve::api::{self, Error, ImportOptions};
use serde_json::json;

fn import(source: &str, options: &serde_json::Value) -> Result<String, Error> {
    let options = ImportOptions::from_json(Some(options))?;
    api::import_document(source, &options).map(|imported| imported.source)
}

/// GFM import: an escaped `.`, `-` or `_` is text of the address cmark-gfm's email scan reads.
#[test]
fn an_escape_in_an_email_address_is_text_of_its_text_node_5732() -> Result<(), Error> {
    for (input, options, expected) in [
        (
            "a foo\\.@bar.example.com b\n",
            json!({"from": "gfm"}),
            "a [foo.\\@bar.example.com](mailto:foo.@bar.example.com) b\n",
        ),
        (
            "a foo\\-@bar.example.com b\n",
            json!({"from": "gfm"}),
            "a [foo-\\@bar.example.com](mailto:foo-@bar.example.com) b\n",
        ),
        (
            "a <foo\\_@bar.example.com> b\n",
            json!({"from": "gfm"}),
            "a <[foo_\\@bar.example.com](mailto:foo_@bar.example.com)> b\n",
        ),
        (
            "a fo\\.o@bar.example.com b\n",
            json!({"from": "gfm"}),
            "a [fo.o@bar.example.com](mailto:fo.o@bar.example.com) b\n",
        ),
        (
            "a foo@bar\\.example.com b\n",
            json!({"from": "gfm"}),
            "a [foo@bar.example.com](mailto:foo@bar.example.com) b\n",
        ),
        (
            "a <foo@bar\\.example.com> b\n",
            json!({"from": "gfm"}),
            "a <[foo@bar.example.com](mailto:foo@bar.example.com)> b\n",
        ),
        (
            "a a+b@b.co\\-m b\n",
            json!({"from": "gfm"}),
            "a [a+b@b.co](mailto:a+b@b.co)-m b\n",
        ),
        (
            "- x\\-1@bar.c\\-o_\n",
            json!({"from": "gfm"}),
            "- x-1@bar.c-o_\n",
        ),
        (
            "(x\\+\\-1@bar-x.com)\n",
            json!({"from": "gfm"}),
            "(x\\+-1@bar-x.com)\n",
        ),
        (
            "a foo\\.@bar.com\\. b\n",
            json!({"from": "gfm"}),
            "a [foo.\\@bar.com](mailto:foo.@bar.com). b\n",
        ),
    ] {
        assert_eq!(import(input, &options)?, expected, "{input:?}");
    }
    Ok(())
}

/// A pointy autolink with U+007F is text, and GFM reads an extended autolink in it; `ftp://` and a host opening