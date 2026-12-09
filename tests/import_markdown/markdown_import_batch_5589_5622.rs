//! Markdown and GFM import shapes where carve-js (micromark) and comrak read differently: carve-rs#5589, #5597,
//! #5598, #5613 and #5622. Each expected source is the carve-js result.
use carve::api::{self, Error, ImportOptions};
use serde_json::json;

fn import(source: &str, options: &serde_json::Value) -> Result<String, Error> {
    let options = ImportOptions::from_json(Some(options))?;
    api::import_document(source, &options).map(|imported| imported.source)
}

#[test]
fn math_in_an_image_description_is_its_content_5589() -> Result<(), Error> {
    for from in ["gfm", "markdown"] {
        let on = json!({"from": from, "math": true});
        assert_eq!(
            import("![a $x$][r]\n\n[r]: /u\n", &on)?,
            "![a x][r]\n\n[r]: /u\n"
        );
        assert_eq!(
            import("![a $x$](/u) ![$$y$$ *b*][r]\n\n[r]: /u\n", &on)?,
            "![a x](/u) ![y b][r]\n\n[r]: /u\n"
        );
    }
    Ok(())
}

#[test]
fn a_note_opener_takes_the_bracket_of_a_link_5597() -> Result<(), Error> {
    let notes = json!({"from": "gfm", "inlineFootnotes": true});
    assert_eq!(
        import("a ^[*em* [l]](u)] b\n", &notes)?,
        "a ^[/em/ [l]](u)] b\n"
    );
    assert_eq!(import("a ^[l](u) b\n", &notes)?, "a ^[l](u) b\n");
    // An escaped caret opens no note, so the link stays.
    assert_eq!(
        import("a \\^[l](u) b ^[x](u \"t\") c\n", &notes)?,
        "a \\^[l](u) b ^[x](u \\\"t\\\") c\n"
    );
    let both = json!({"from": "markdown", "inlineFootnotes": true, "attributes": true});
    assert_eq!(
        import("^[see [x]](javascript:x)]\n", &both)?,
        "^[see [x]](javascript:x)]\n"
    );
    Ok(())
}

#[test]
fn an_attribute_line_ends_lazy_continuation_5598() -> Result<(), Error> {
    let attrs = json!({"from": "markdown", "attributes": true});
    for (input, expected) in [
        (" - {.c}\n  para [t]{.d}\n", "- {.c}\n\npara [t]{.d}\n"),
        ("> {.c}\npara\n", "> {.c}\n\npara\n"),
        (
            "- a\n  - {.c}\n  para\n  more\n",
            "- a\n  - {.c}\n\n  para\n  more\n",
        ),
        (
            "- a\n  - {.c}\npara\n- b\n",
            "- a\n  - {.c}\n\npara\n\n- b\n",
        ),
        ("> - {.c}\n> para\n", "> - {.c}\n>\n> para\n"),
        // Not lazy: the line continues the item, and the attribute line gives it its class.
        ("- {.c}\n  para [t]{.d}\n", "- {.c}\n  para [t]{.d}\n"),
    ] {
        assert_eq!(import(input, &attrs)?, expected, "{input:?}");
    }
    Ok(())
}

#[test]
fn a_blank_line_in_a_directive_in_a_list_item_keeps_the_paragraphs_5613() -> Result<(), Error> {
    for from in ["markdown", "gfm"] {
        let options = json!({"from": from});
        assert_eq!(
            import("- :::note\n  x\n  \n  y\n  :::\n", &options)?,
            "- ::: note\n  x\n\n  y\n  :::\n"
        );
        assert_eq!(
            import("- :::note\n  x\n\n  y\n  :::\n- b\n", &options)?,
            "- ::: note\n  x\n\n  y\n  :::\n\n- b\n"
        );
        assert_eq!(
            import("- :::note\n  x\n  y\n  :::\n- b\n", &options)?,
            "- ::: note\n  x\n  y\n  :::\n- b\n"
        );
    }
    Ok(())
}

#[test]
fn lists_past_comrak_chain_cap_nest_5622() -> Result<(), Error> {
    for from in ["gfm", "markdown"] {
        for depth in [49, 50, 51, 75, 100] {
            let input = format!("{}a\n", "- ".repeat(depth));
            assert_eq!(
                import(&input, &json!({"from": from}))?,
                input,
                "{from} {depth}"
            );
        }
        // The rest read past the cap still finds the document's definitions.
        let input = format!(
            "{}[x][r] and [^n]\n\n[r]: /u\n\n[^n]: note\n",
            "- ".repeat(80)
        );
        let source = import(&input, &json!({"from": from}))?;
        assert!(source.contains("- [x][r]"), "{from}: {source}");
        let refused = import(&format!("{}a\n", "- ".repeat(101)), &json!({"from": from}));
        assert!(
            matches!(&refused, Err(e) if e.category() == "import-input-invalid"),
            "{from}"
        );
    }
    Ok(())
}
