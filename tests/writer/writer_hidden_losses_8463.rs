//! C2-W-117: each changed value is reported at its own path, also inside a flattened wrapper
//! (carve#8463) and behind a raw citation that joins the text before it (carve#8464).
use crate::tree_losses::beside_the_list;
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};

const STRUCTURE: &str = "structure-unspellable";
const FIELD: &str = "field-unspellable";
const NOTE: &str = r#"{"type":"comment","form":"line","value":"note"}"#;

fn check(nodes: &str, source: &str, losses: &[(&str, &str)]) -> Result<(), Error> {
    let wire = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{nodes}]}}],
        "extensions":[{{"name":"ex.e","version":"1","required":false,"slots":[]}}]}}"#
    );
    let tree = decode_tree(&wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, source, "{nodes}");
    let found: Vec<(String, &str)> = beside_the_list(&result.diagnostics)
        .into_iter()
        .map(|entry| (entry.code.to_string(), entry.path.as_deref().unwrap_or("")))
        .collect();
    let found: Vec<(&str, &str)> = found.iter().map(|(c, p)| (c.as_str(), *p)).collect();
    assert_eq!(found, losses, "{nodes}");
    Ok(())
}

fn small_caps(nodes: &str) -> String {
    format!(r#"{{"type":"small_caps","children":[{nodes}]}}"#)
}

#[test]
fn a_comment_and_the_text_it_takes_lose_their_values_in_small_caps() -> Result<(), Error> {
    let text = r#"{"type":"text","value":"xy\nz"}"#;
    check(
        &small_caps(&format!("{NOTE},{text}")),
        "%% notexy\nz\n",
        &[
            (STRUCTURE, "/children/0/children/0"),
            (FIELD, "/children/0/children/0/children/0/value"),
            (FIELD, "/children/0/children/0/children/1/value"),
        ],
    )?;
    // The comment and the text in different wrappers.
    check(
        &format!("{},{}", small_caps(NOTE), small_caps(text)),
        "%% notexy\nz\n",
        &[
            (STRUCTURE, "/children/0/children/0"),
            (FIELD, "/children/0/children/0/children/0/value"),
            (STRUCTURE, "/children/0/children/1"),
            (FIELD, "/children/0/children/1/children/0/value"),
        ],
    )
}

#[test]
fn a_comment_that_ends_its_line_keeps_its_value() -> Result<(), Error> {
    let text = r#"{"type":"soft_break"},{"type":"text","value":"xy"}"#;
    check(
        &small_caps(&format!("{NOTE},{text}")),
        "%% note\nxy\n",
        &[(STRUCTURE, "/children/0/children/0")],
    )
}

#[test]
fn a_fallback_is_flattened_like_small_caps() -> Result<(), Error> {
    check(
        &format!(
            r#"{{"type":"inline_extension","name":"ex.e","version":"1","children":[],"fallback":[{NOTE},{{"type":"strong","children":[{{"type":"text","value":"q"}}]}},{{"type":"text","value":"xy\nz"}}]}}"#
        ),
        "%% note{*q*}xy\nz\n",
        &[
            (STRUCTURE, "/children/0/children/0"),
            (FIELD, "/children/0/children/0/fallback/0/value"),
            (STRUCTURE, "/children/0/children/0/fallback/1"),
            (FIELD, "/children/0/children/0/fallback/1/children/0/value"),
            (FIELD, "/children/0/children/0/fallback/2/value"),
        ],
    )
}

#[test]
fn a_text_behind_joined_raw_citations_loses_its_value() -> Result<(), Error> {
    let citations = r#"{"type":"text","value":"a"},{"type":"citation_group","raw":"abc","children":[]},{"type":"citation_group","raw":" %% ](u)","children":[]}"#;
    let lost = [
        (STRUCTURE, "/children/0/children/1"),
        (STRUCTURE, "/children/0/children/2"),
    ];
    let source = "aabc %% ](u)xy\nz\n";
    check(
        &format!(r#"{citations},{{"type":"text","value":"xy\nz"}}"#),
        source,
        &[&lost[..], &[(FIELD, "/children/0/children/3/value")]].concat(),
    )?;
    // Each piece of a split text that the comment takes or that holds the line feed (C2-A-040).
    check(
        &format!(
            r#"{citations},{{"type":"text","value":"x"}},{{"type":"text","value":"y"}},{{"type":"text","value":"\nz"}}"#
        ),
        source,
        &[
            &lost[..],
            &[
                (FIELD, "/children/0/children/3/value"),
                (FIELD, "/children/0/children/4/value"),
                (FIELD, "/children/0/children/5/value"),
            ],
        ]
        .concat(),
    )
}

#[test]
fn a_comment_block_takes_nothing_from_the_next_block() -> Result<(), Error> {
    let wire = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{NOTE},{NOTE},{{"type":"paragraph","children":[{}]}}]}}"#,
        small_caps(r#"{"type":"text","value":"xy"}"#)
    );
    let tree = decode_tree(&wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .map(|e| e.path.as_deref())
        .collect();
    assert_eq!(paths, [Some("/children/2/children/0")], "{}", result.source);
    Ok(())
}

#[test]
fn a_comment_split_over_raw_citations_takes_the_text_behind_it() -> Result<(), Error> {
    check(
        r#"{"type":"text","value":"a"},{"type":"citation_group","raw":"abc %","children":[]},{"type":"citation_group","raw":"% ](u)","children":[]},{"type":"text","value":"xy\nz"}"#,
        "aabc %% ](u)xy\nz\n",
        &[
            (STRUCTURE, "/children/0/children/1"),
            (STRUCTURE, "/children/0/children/2"),
            (FIELD, "/children/0/children/3/value"),
        ],
    )
}

#[test]
fn an_empty_ruby_changes_no_comment() -> Result<(), Error> {
    check(
        &format!(
            r#"{{"type":"text","value":"a"}},{NOTE},{{"type":"ruby","pairs":[]}},{{"type":"soft_break"}},{{"type":"text","value":"b"}}"#
        ),
        "a %% note\nb\n",
        &[(STRUCTURE, "/children/0/children/2")],
    )
}

#[test]
fn a_comment_takes_the_backslash_of_a_hard_break() -> Result<(), Error> {
    check(
        &format!(
            r#"{{"type":"inline_extension","name":"ex.e","version":"1","children":[],"fallback":[{{"type":"text","value":"a "}},{NOTE},{{"type":"hard_break"}},{{"type":"text","value":"b"}}]}}"#
        ),
        "a  %% note\\\nb\n",
        &[
            (STRUCTURE, "/children/0/children/0"),
            (FIELD, "/children/0/children/0/fallback/1/value"),
            (STRUCTURE, "/children/0/children/0/fallback/2"),
        ],
    )
}
