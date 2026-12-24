//! Matching marks before a suffix, and padding dropped at a line end behind a wrapper.
use carve::api::{Carve, Error, FormatOptions, TreeReadOptions, WriteOptions, decode_tree};
use text_language::check_language;

#[path = "support/text_language.rs"]
mod text_language;

const FIELD: &str = "field-unspellable";
const STRUCTURE: &str = "structure-unspellable";

fn check(block: &str, source: &str, losses: &[(&str, &str)]) -> Result<(), Error> {
    let wire = format!(r#"{{"type":"document","astVersion":"3.0","children":[{block}]}}"#);
    let tree = decode_tree(&wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, source, "{block}");
    let found: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| (entry.code.as_str(), entry.path.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(found, losses, "{block}");
    Ok(())
}

fn paragraph(children: &str) -> String {
    format!(r#"{{"type":"paragraph","children":[{children}]}}"#)
}

#[test]
fn a_language_behind_a_matching_mark_changes_nothing() -> Result<(), Error> {
    for (pair, mark) in [("strong", "*"), ("emphasis", "/")] {
        let text = |value: &str| format!(r#"{{"type":"text","value":"{value}"}}"#);
        let raw = format!(r#"{{"type":"citation_group","raw":"x{mark}{mark}}}","children":[]}}"#);
        for (before, value) in [
            (String::new(), format!("x{mark}")),
            (String::new(), format!("x{mark} ")),
            (String::new(), format!("x{mark} y {mark} ")),
            (String::new(), format!("x {mark} ")),
            (String::new(), "x ".to_string()),
            (String::new(), "x y ".to_string()),
            (text("w "), format!("x{mark}{mark} ")),
            (text(&format!("x{{{mark}}}")), "b ".to_string()),
            (
                text(&format!("x{{{mark}}}")),
                format!("b{mark}{mark}{mark}"),
            ),
            (raw, "b ".to_string()),
            (text("a"), format!("b{{{mark}}}c ")),
        ] {
            let comma = if before.is_empty() { "" } else { "," };
            check_language(&format!(
                r#"{{"type":"{pair}","children":[{before}{comma}{{"type":"text","value":"{value}","lang":"fr"}}]}}"#
            ))?;
        }
    }
    Ok(())
}

#[test]
fn a_mark_that_would_close_the_braces_early_keeps_the_bare_pair() -> Result<(), Error> {
    let pair =
        |children: &str| paragraph(&format!(r#"{{"type":"strong","children":[{children}]}}"#));
    // The closer stands in the raw spelling of the last child.
    check(
        &pair(r#"{"type":"abbreviation","key":"x**}b**","namespace":"abbr","lang":"fr"}"#),
        "*x**}b**{:fr}*\n",
        &[(STRUCTURE, "/children/0/children/0/children/0")],
    )?;
    // The language of a text is not written behind it.
    for children in [
        r#"{"type":"citation_group","raw":"x**","children":[]},{"type":"text","value":"}b ","lang":"fr"}"#,
        r#"{"type":"text","value":"x{***}"},{"type":"text","value":"b ","lang":"fr"}"#,
    ] {
        check_language(&format!(r#"{{"type":"strong","children":[{children}]}}"#))?;
    }
    Ok(())
}

#[test]
fn an_invisible_final_sibling_exposes_the_joined_padding() -> Result<(), Error> {
    for wrapper in [
        r#"{"type":"small_caps","children":[]}"#,
        r#"{"type":"small_caps","children":[{"type":"text","value":""}]}"#,
    ] {
        check(
            &paragraph(&format!(
                r#"{{"type":"text","value":" a"}},{{"type":"text","value":" b "}},{wrapper}"#
            )),
            " a b \n",
            &[
                (FIELD, "/children/0/children/0/value"),
                (FIELD, "/children/0/children/1/value"),
                (STRUCTURE, "/children/0/children/2"),
            ],
        )?;
    }
    Ok(())
}

#[test]
fn a_final_text_trims_the_padding_without_a_loss() -> Result<(), Error> {
    // C2-W-151: the writer drops this padding itself, so it reports none.
    check(
        &paragraph(
            r#"{"type":"text","value":" a"},{"type":"text","value":" b "},{"type":"small_caps","children":[]},{"type":"text","value":""}"#,
        ),
        " a b\n",
        &[
            (FIELD, "/children/0/children/0/value"),
            (STRUCTURE, "/children/0/children/2"),
        ],
    )
}

fn cell_row(children: &str) -> String {
    let cell = |children: &str| {
        format!(
            r#"{{"type":"table_cell","header":false,"children":[{{"type":"cell_paragraph","children":[{children}]}}]}}"#
        )
    };
    format!(
        r#"{{"type":"table","columns":[{{"type":"table_column"}},{{"type":"table_column"}}],"children":[{{"type":"table_body","children":[{{"type":"table_row","children":[{},{}]}}]}}]}}"#,
        cell(children),
        cell(r#"{"type":"code","value":"c"}"#),
    )
}

const CELL: &str = "/children/0/children/0/children/0/children/0/children/0/children";

#[test]
fn a_final_text_in_a_cell_leaves_the_padding_to_the_reader() -> Result<(), Error> {
    check(
        &cell_row(
            r#"{"type":"text","value":" a"},{"type":"text","value":" b "},{"type":"small_caps","children":[]},{"type":"text","value":""}"#,
        ),
        "|  a b  | `c` |\n",
        &[
            (FIELD, &format!("{CELL}/0/value")),
            (FIELD, &format!("{CELL}/1/value")),
            (STRUCTURE, &format!("{CELL}/2")),
        ],
    )
}

#[test]
fn a_dropped_blank_text_passes_its_line_end_on() -> Result<(), Error> {
    // The position keeps the blank text out of the joined run.
    let children = r#"{"type":"text","value":" a"},{"type":"text","value":" b "},{"type":"text","value":" ","pos":{"startLine":1,"endLine":1,"startColumn":1,"endColumn":2,"startOffset":0,"endOffset":1}}"#;
    check(
        &cell_row(children),
        "|  a b | `c` |\n",
        &[(FIELD, &format!("{CELL}/0/value"))],
    )?;
    check(
        &paragraph(&format!(
            r#"{children},{{"type":"soft_break"}},{{"type":"text","value":"z"}}"#
        )),
        " a b\nz\n",
        &[(FIELD, "/children/0/children/0/value")],
    )
}

#[test]
fn a_line_block_drops_padding_before_a_wrapped_line_feed() -> Result<(), Error> {
    let line = |tail: &str| {
        format!(
            r#"{{"type":"line_block","children":[{{"type":"line","children":[{{"type":"text","value":"a\r\nb"}},{{"type":"text","value":" c "}},{tail}]}}]}}"#
        )
    };
    let first = (FIELD, "/children/0/children/0/children/0/value");
    let second = (FIELD, "/children/0/children/0/children/1/value");
    let wrapper = (STRUCTURE, "/children/0/children/0/children/2");
    check(
        &line(
            r#"{"type":"small_caps","children":[{"type":"soft_break"}]},{"type":"text","value":"z"}"#,
        ),
        "::: |\na\r\nb c \nz\n:::\n",
        &[
            first,
            second,
            wrapper,
            (STRUCTURE, "/children/0/children/0/children/2/children/0"),
        ],
    )?;
    check(
        &line(r#"{"type":"small_caps","children":[]}"#),
        "::: |\na\r\nb c \n:::\n",
        &[first, second, wrapper],
    )?;
    // C2-B-135: percent signs are literal here, so the space before them stays.
    check(
        &line(r#"{"type":"citation_group","raw":"%% hi","children":[]}"#),
        "::: |\na\r\nb c %% hi\n:::\n",
        &[first, wrapper],
    )
}

#[test]
fn an_unattached_attribute_block_stays_one_literal_atom() -> Result<(), Error> {
    // C2-I-035, carve-rs 6104.
    for source in [
        "{k--=a}=\n",
        "x{k--=a}=\n",
        "{k=\"--=a\"}=\n",
        "x{_=*{/a/}_}\n",
    ] {
        let formatted = Carve::new().format(source, &FormatOptions::default())?;
        assert_eq!(formatted, source);
    }
    Ok(())
}
