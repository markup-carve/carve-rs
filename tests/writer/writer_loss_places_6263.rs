//! One report for each loss of a supplied tree, at the node or field that does not read back (C2-W-117, carve-rs#6263).

use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};

const FIELD: &str = "field-unspellable";
const NODE: &str = "structure-unspellable";

fn check(nodes: &str, source: &str, losses: &[(&str, &str)]) -> Result<(), Error> {
    let tree = format!(r#"{{"type":"document","astVersion":"3.0","children":[{nodes}]}}"#);
    let tree = decode_tree(&tree, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let got: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| {
            (
                entry.code.as_str(),
                entry.path.as_deref().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(result.source, source, "{nodes}");
    assert_eq!(got, losses, "{nodes}");
    Ok(())
}

fn paragraph(nodes: &str) -> String {
    format!(r#"{{"type":"paragraph","children":[{nodes}]}}"#)
}

#[test]
fn an_empty_text_at_the_end_is_reported_at_its_own_place() -> Result<(), Error> {
    let empty = r#"{"type":"text","value":""}"#;
    let code = r#"{"type":"code","value":"c"}"#;
    check(
        &paragraph(&format!("{code},{empty}")),
        "`c`\n",
        &[(NODE, "/children/0/children/1")],
    )?;
    check(
        &format!(r#"{{"type":"heading","level":1,"children":[{code},{empty}]}}"#),
        "= `c`\n",
        &[(NODE, "/children/0/children/1")],
    )?;
    // Beside another text it is a part of that text.
    check(
        &paragraph(&format!(r#"{{"type":"text","value":"a"}},{empty}"#)),
        "a\n",
        &[],
    )
}

#[test]
fn a_language_that_is_no_tag_is_the_only_loss() -> Result<(), Error> {
    for lang in ["a b", "ä", "de-", "-de"] {
        check(
            &format!(
                r#"{{"type":"div","lang":"{lang}","attrs":{{"id":"i"}},"children":[{}]}}"#,
                paragraph(r#"{"type":"text","value":"x"}"#)
            ),
            "{#i}\n:::\nx\n:::\n",
            &[(FIELD, "/children/0/lang")],
        )?;
        check(
            &paragraph(&format!(
                r#"{{"type":"link","href":"/u","lang":"{lang}","attrs":{{"classes":["c"],"keyValues":[["k","v"]]}},"children":[{{"type":"text","value":"x"}}]}}"#
            )),
            "[x](/u){.c k=v}\n",
            &[(FIELD, "/children/0/children/0/lang")],
        )?;
    }
    Ok(())
}

#[test]
fn a_node_that_is_lost_whole_loses_no_attributes_of_its_own() -> Result<(), Error> {
    check(
        &paragraph(
            r#"{"type":"text","value":"a "},{"type":"raw_inline","format":"=1","value":"a","attrs":{"id":"i"}}"#,
        ),
        "a `a`{==1}\n",
        &[(NODE, "/children/0/children/1")],
    )
}

#[test]
fn a_comment_that_ends_itself_is_a_loss_of_its_value() -> Result<(), Error> {
    check(
        &paragraph(
            r#"{"type":"strong","children":[{"type":"comment","form":"braced","value":"%}"}]}"#,
        ),
        "{*{% %} %}*}\n",
        &[(FIELD, "/children/0/children/0/children/0/value")],
    )?;
    check(
        &paragraph(
            r#"{"type":"strong","children":[{"type":"text","value":"a "},{"type":"comment","form":"braced","value":"x"}]}"#,
        ),
        "{*a {% x %}*}\n",
        &[],
    )
}
