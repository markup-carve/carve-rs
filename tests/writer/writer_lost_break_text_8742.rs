//! C2-W-088, C2-W-117: the text behind a break that does not read back keeps its escapes, and each lost node is reported
//! (carve#8742).
use crate::tree_losses::{FIELD, NODE, block, check, hard, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

fn term(content: &Value) -> Value {
    block("definition_term", content)
}

fn description(content: &Value) -> Value {
    let paragraph = block("paragraph", content);
    block("definition_description", &json!([paragraph]))
}

fn check_lost(node: Value, source: &str, lost: &[&str]) -> Result<(), Error> {
    let losses: Vec<_> = lost.iter().map(|path| (NODE, *path)).collect();
    check(&[node], source, &losses)
}

#[test]
fn lines_of_a_line_block() -> Result<(), Error> {
    let line = |content: &Value| block("line_block", &json!([block("line", content)]));
    let b = text("*b*");
    check_lost(
        line(&json!([hard(), text("a--")])),
        "::: |\n\\\na-\\-\n:::\n",
        &["/0/0/0"],
    )?;
    check_lost(
        line(&json!([hard(), hard(), b])),
        "::: |\n\\\n\\\n\\*b*\n:::\n",
        &["/0/0/0", "/0/0/1"],
    )?;
    check_lost(
        line(&json!([block("small_caps", &json!([hard(), text("b")]))])),
        "::: |\n\\\nb\n:::\n",
        &["/0/0/0"],
    )?;
    // Nothing behind the last hard break of a line starts another one.
    check_lost(
        line(&json!([hard(), soft()])),
        "::: |\n\\\n:::\n",
        &["/0/0/1"],
    )?;
    let caps = block("small_caps", &json!([soft()]));
    let lines = json!([
        block("line", &json!([hard(), caps])),
        block("line", &json!([b]))
    ]);
    check_lost(
        block("line_block", &lines),
        "::: |\n\\\n\\*b*\n:::\n",
        &["/0/0/1", "/0/0/1/0"],
    )?;
    let lines = json!([block("line", &json!([hard()])), block("line", &json!([b]))]);
    check_lost(block("line_block", &lines), "::: |\n\\\n\\*b*\n:::\n", &[])
}

#[test]
fn entries_of_a_definition_list() -> Result<(), Error> {
    let (a, c, k) = (text("*a*"), text("*c*"), term(&json!([text("k")])));
    let b = description(&json!([text("*b*")]));
    for (entries, source, lost) in [
        (
            json!([
                term(&json!([text("x"), hard(), soft(), a])),
                b,
                term(&json!([c]))
            ]),
            ":: x\\\n\n   \\*a*\n: \\*b*\n:: \\*c*\n",
            vec!["/0/0/2", "/0/1", "/0/2"],
        ),
        (
            json!([
                term(&json!([text("x"), soft(), soft(), a, soft(), soft(), c])),
                b
            ]),
            ":: x\n\n   \\*a*\n\n   \\*c*\n: \\*b*\n",
            vec!["/0/0/2", "/0/0/5", "/0/1"],
        ),
        (
            json!([k, description(&json!([soft()])), term(&json!([a]))]),
            ":: k\n:\n:: \\*a*\n",
            vec!["/0/1", "/0/1/0/0", "/0/2"],
        ),
        (
            json!([k, description(&json!([text("")])), term(&json!([a]))]),
            ":: k\n:\n:: \\*a*\n",
            vec!["/0/1", "/0/2"],
        ),
        (
            json!([k, description(&json!([soft(), c])), term(&json!([a]))]),
            ":: k\n:\n  \\*c*\n:: \\*a*\n",
            vec!["/0/1", "/0/2"],
        ),
        (
            json!([k, b, description(&json!([soft()])), term(&json!([c])), b]),
            ":: k\n: \\*b*\n:\n:: \\*c*\n: \\*b*\n",
            vec!["/0/2", "/0/2/0/0"],
        ),
        (
            json!([term(&json!([soft(), a])), b]),
            "::\n   \\*a*\n: \\*b*\n",
            vec!["/0"],
        ),
        (
            json!([
                description(&json!([text("b"), soft(), soft()])),
                term(&json!([a]))
            ]),
            ": b\n:: \\*a*\n",
            vec!["/0", "/0/0/0/1", "/0/0/0/2"],
        ),
        (
            json!([term(&json!([soft()])), b]),
            ": \\*b*\n",
            vec!["/0", "/0/0"],
        ),
        (
            json!([term(&json!([text("")])), k, b]),
            ":: k\n: \\*b*\n",
            vec!["/0/0"],
        ),
    ] {
        check_lost(block("definition_list", &entries), source, &lost)?;
    }
    Ok(())
}

#[test]
fn entries_of_other_blocks() -> Result<(), Error> {
    let (a, c, k) = (text("*a*"), text("*c*"), term(&json!([text("k")])));
    let b = description(&json!([text("*b*")]));
    let lost_term = term(&json!([soft(), c]));
    let blank = description(&json!([soft()]));
    let entry = |blocks: &Value| block("definition_description", blocks);
    let quote = entry(&json!([block(
        "block_quote",
        &json!([block("paragraph", &json!([a]))])
    )]));
    let mut attributed = block("paragraph", &json!([a]));
    if let Some(fields) = attributed.as_object_mut() {
        fields.insert("attrs".into(), json!({"id": "b"}));
    }
    let empty = block("paragraph", &json!([]));
    let paragraph = block("paragraph", &json!([c]));
    let last = term(&json!([a]));
    for (entries, source, lost) in [
        (
            json!([k, quote, description(&json!([soft(), c])), b]),
            ":: k\n: > \\*a*\n:\n  \\*c*\n: \\*b*\n",
            vec!["/0/2"],
        ),
        (
            json!([lost_term, quote, b]),
            "::\n   \\*c*\n: > \\*a*\n: \\*b*\n",
            vec!["/0"],
        ),
        (
            json!([lost_term, b, entry(&json!([attributed]))]),
            "::\n   \\*c*\n: \\*b*\n: {#b}\n  \\*a*\n",
            vec!["/0"],
        ),
        (
            json!([k, entry(&json!([empty, paragraph])), last]),
            ":: k\n: \\*c*\n:: \\*a*\n",
            vec!["/0/1/0"],
        ),
        (
            json!([k, entry(&json!([paragraph, empty])), blank, last]),
            ":: k\n: \\*c*\n:\n:: \\*a*\n",
            vec!["/0/1/1", "/0/2", "/0/2/0/0"],
        ),
        (
            json!([k, description(&json!([soft(), soft()])), last]),
            ":: k\n:\n:: \\*a*\n",
            vec!["/0/1", "/0/1/0/0", "/0/1/0/1", "/0/2"],
        ),
    ] {
        check_lost(block("definition_list", &entries), source, &lost)?;
    }
    Ok(())
}

/// A paragraph of one CR reads back as a blank line, so the text behind it is compared with its own paragraph.
#[test]
fn a_cr_beside_a_paragraph_without_children() -> Result<(), Error> {
    let paragraph = |content: &Value| block("paragraph", content);
    let quoted = [
        paragraph(&json!([])),
        paragraph(&json!([text("\r")])),
        paragraph(&json!([text("*a*")])),
    ];
    check(
        &[block("block_quote", &json!(quoted))],
        "> \r\n>\n> \\*a*\n",
        &[(NODE, "/0/0"), (FIELD, "/0/1/0/value")],
    )
}

#[test]
fn a_long_list_behind_a_lost_entry() -> Result<(), Error> {
    let count = 300;
    let mut entries = vec![term(&json!([text("k")])), description(&json!([soft()]))];
    entries.resize(count + 2, description(&json!([text("*b*")])));
    let definitions = block("definition_list", &json!(entries));
    let paths: Vec<_> = (1..count + 2).map(|at| format!("/0/0/{at}")).collect();
    let mut lost: Vec<_> = paths.iter().map(String::as_str).collect();
    lost.insert(1, "/0/0/1/0/0");
    let source = format!("> :: k\n> :\n{}", "> : \\*b*\n".repeat(count));
    check_lost(block("block_quote", &json!([definitions])), &source, &lost)
}

/// The content of a list that no term opens is still written, so what its lines lose is reported beside the list.
#[test]
fn losses_inside_a_list_that_no_term_opens() -> Result<(), Error> {
    let list = |content: &Value| {
        let entry = block("definition_description", &json!([content]));
        block("definition_list", &json!([entry]))
    };
    let cell = |content: &Value| {
        let cell = json!({"type": "table_cell", "header": false, "children": [block("cell_paragraph", content)]});
        let body = block("table_body", &json!([block("table_row", &json!([cell]))]));
        json!({"type": "table", "columns": [{"type": "table_column"}], "children": [body]})
    };
    let lines = block(
        "line_block",
        &json!([block(
            "line",
            &json!([text("a"), soft(), block("highlight", &json!([]))])
        )]),
    );
    check_lost(
        list(&lines),
        ": ::: |\n  a\n\n  :::\n",
        &["/0", "/0/0/0/0/1", "/0/0/0/0/2"],
    )?;
    let value = "/0/0/0/0/0/0/0/1/value";
    check(
        &[list(&cell(&json!([hard(), text("a\r\nb")])))],
        ": | \\ |\n  + a\r b |\n",
        &[(NODE, "/0"), (FIELD, value)],
    )?;
    // The writer writes this cell from a copy of the tree.
    let strong = block("strong", &json!([hard()]));
    check(
        &[list(&cell(&json!([strong, text("a\r\nb")])))],
        ": | \\ |\n  + a\r b |\n",
        &[(NODE, "/0"), (NODE, "/0/0/0/0/0/0/0/0"), (FIELD, value)],
    )
}
