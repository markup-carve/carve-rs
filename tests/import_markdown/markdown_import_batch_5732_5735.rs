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
/// with U+007F stay text.
#[test]
fn a_pointy_autolink_with_u007f_is_text_an_extended_autolink_reads_5735() -> Result<(), Error> {
    for (input, options, expected) in [
        (
            "a <http://x\u{7f}y> b\n",
            json!({"from": "gfm"}),
            "a <[http://x\u{7f}y>](http://x%7Fy>) b\n",
        ),
        (
            "*<https://x\u{7f}y/z>*\n",
            json!({"from": "gfm"}),
            "/<[https://x\u{7f}y/z>](https://x%7Fy/z>)/\n",
        ),
        (
            "# <ftp://x\u{7f}y>\n",
            json!({"from": "gfm"}),
            "= <ftp://x\u{7f}y>\n",
        ),
        (
            "a <http://\u{7f}x> b\n",
            json!({"from": "gfm"}),
            "a <http://\u{7f}x> b\n",
        ),
        (
            "a <http://x\u{7f}y> b\n",
            json!({"from": "markdown"}),
            "a <http://x\u{7f}y> b\n",
        ),
        (
            "a ftp://x.com b\n",
            json!({"from": "gfm"}),
            "a ftp://x.com b\n",
        ),
        (
            "ftp://a@b.com\n",
            json!({"from": "gfm"}),
            "ftp://[a@b.com](mailto:a@b.com)\n",
        ),
        (
            "a http://\u{7f}x.com b\n",
            json!({"from": "gfm"}),
            "a http://\u{7f}x.com b\n",
        ),
    ] {
        assert_eq!(import(input, &options)?, expected, "{input:?}");
    }
    Ok(())
}

/// An item that cannot interrupt a paragraph continues the paragraph a lazy line ended.
#[test]
fn an_item_that_cannot_interrupt_continues_the_paragraph_5733() -> Result<(), Error> {
    for (input, options, expected) in [
        (
            "1. {.c}\npara\n2. b\n",
            json!({"from": "markdown", "attributes": true}),
            ". {.c}\n\npara\n2. b\n",
        ),
        (
            "1. {.c}\npara\n2) b\n3. c\n- d\n",
            json!({"from": "markdown", "attributes": true}),
            ". {.c}\n\npara\n2) b\n3. c\n\n- d\n",
        ),
        (
            "1. {.c}\npara\n2. b\n\n3. c\n",
            json!({"from": "markdown", "attributes": true}),
            ". {.c}\n\npara\n2. b\n\n{start=3}\n. c\n",
        ),
        (
            "- {.c}\npara\n-\n",
            json!({"from": "markdown", "attributes": true}),
            "- {.c}\n\n== para\n",
        ),
        (
            "- {.c}\npara\n*\npara2\n",
            json!({"from": "markdown", "attributes": true}),
            "- {.c}\n\npara\n*\npara2\n",
        ),
        (
            "1. {.c}\npara\n2. # h\n",
            json!({"from": "markdown", "attributes": true}),
            ". {.c}\n\npara\n2. # h\n",
        ),
        (
            "1. {.c}\npara\n02. > q\npara2\n",
            json!({"from": "markdown", "attributes": true}),
            ". {.c}\n\npara\n02. > q\npara2\n",
        ),
        (
            "- a\n  1. {.c}\n  para\n  2) b\n\n     c\n  3. d\n",
            json!({"from": "markdown", "attributes": true}),
            "- a\n  . {.c}\n\n  para\n  2) b\n\n  c\n  3. d\n",
        ),
        (
            "1. {.c}\npara\n2. b\n   - x\n- c\n",
            json!({"from": "markdown", "attributes": true}),
            ". {.c}\n\npara\n2. b\n\n- x\n- c\n",
        ),
        (
            "> 1. {.c}\n> para\n> 2. b\n",
            json!({"from": "markdown", "attributes": true}),
            "> . {.c}\n>\n> para\n> 2. b\n",
        ),
        (
            "1. {.c}\npara\n2. # h\n   more\n",
            json!({"from": "markdown", "attributes": true}),
            ". {.c}\n\npara\n2. # h\nmore\n",
        ),
        (
            "1. {.c}\npara\n2. > q\n   > r\n",
            json!({"from": "markdown", "attributes": true}),
            ". {.c}\n\npara\n2. > q\n\n> r\n",
        ),
        (
            "> 1. {.c}\n> para\n> 2. > q\n> para2\n",
            json!({"from": "markdown", "attributes": true}),
            "> . {.c}\n>\n> para\n> 2. > q\n> para2\n",
        ),
    ] {
        assert_eq!(import(input, &options)?, expected, "{input:?}");
    }
    Ok(())
}
