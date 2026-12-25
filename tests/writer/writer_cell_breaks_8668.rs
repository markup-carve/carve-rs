//! Breaks that a table cell or a line block writes as something else (carve#8668).
use crate::tree_losses::{FIELD, NODE, block, check, comment, extension, hard, row, soft, text};
use carve::api::Error;
use serde_json::json;

#[test]
fn every_break_in_a_cell_is_reported() -> Result<(), Error> {
    let (a, b, c) = (text("a"), text("b"), text("c"));
    let code = json!({"type": "code", "value": "b"});
    let cell = "/0/0/0/0/0";
    for (cells, source, losses) in [
        (
            vec![json!([a, soft(), b, soft(), c])],
            "| a b c |\n",
            vec![(NODE, "/1"), (NODE, "/3")],
        ),
        (
            vec![json!([a, soft(), b, hard(), c])],
            "| a b\\ |\n+ c |\n",
            vec![(NODE, "/1")],
        ),
        (
            vec![json!([a, soft(), code, soft(), c, soft(), text("d")])],
            "| a `b` c d |\n",
            vec![(NODE, "/1"), (NODE, "/3"), (NODE, "/5")],
        ),
        (
            vec![json!([comment("line", "x"), soft(), b])],
            "| %% x b |\n",
            vec![(FIELD, "/0/value"), (NODE, "/1"), (FIELD, "/2/value")],
        ),
        // C2-W-067: each lost break is a space of its own.
        (
            vec![json!([a, soft(), soft(), b])],
            "| a  b |\n",
            vec![(NODE, "/1"), (NODE, "/2")],
        ),
        // A code span has no value the comment could take over, so the node itself is gone.
        (
            vec![json!([comment("line", "x"), soft(), code])],
            "| %% x `b` |\n",
            vec![(FIELD, "/0/value"), (NODE, "/1"), (NODE, "/2")],
        ),
        // An empty text has no value to lose either.
        (
            vec![json!([comment("line", "x"), soft(), text("")])],
            "| %% x  |\n",
            vec![(NODE, "/1"), (NODE, "/2")],
        ),
        // The strong reads back, so only its break is lost (C2-W-124).
        (
            vec![json!([block("strong", &json!([a, soft(), b]))])],
            "| *a b* |\n",
            vec![(NODE, "/0/1")],
        ),
        // C2-I-102: a hard break that ends the cell reads back.
        (vec![json!([a, hard()])], "| a\\  |\n", vec![]),
    ] {
        let paths: Vec<_> = losses
            .iter()
            .map(|(code, at)| (*code, format!("{cell}{at}")))
            .collect();
        let losses: Vec<_> = paths
            .iter()
            .map(|(code, at)| (*code, at.as_str()))
            .collect();
        check(&[row(&cells)], source, &losses)?;
    }
    check(
        &[row(&[
            json!([a, soft(), b]),
            json!([a, soft(), b, soft(), c]),
        ])],
        "| a b | a b c |\n",
        &[
            (NODE, "/0/0/0/0/0/1"),
            (NODE, "/0/0/0/1/0/1"),
            (NODE, "/0/0/0/1/0/3"),
        ],
    )
}

/// The pair cannot cross the lines of the block, so it is gone together with its breaks.
#[test]
fn a_strong_over_lines_of_a_line_block_reports_its_breaks() -> Result<(), Error> {
    for between in [soft(), hard()] {
        let strong = block("strong", &json!([text("a"), between, text("b")]));
        let line = block("line", &json!([strong]));
        check(
            &[block("line_block", &json!([line]))],
            "::: |\n*a\nb*\n:::\n",
            &[(NODE, "/0/0/0"), (NODE, "/0/0/0/1")],
        )?;
    }
    Ok(())
}

/// An empty text beside the comment is equal to no text (C2-A-161).
#[test]
fn an_empty_text_behind_a_comment_in_a_line_block_is_no_loss() -> Result<(), Error> {
    let line = block("line", &json!([text("a"), comment("line", "x"), text("")]));
    check(
        &[block("line_block", &json!([line]))],
        "::: |\na\n:::\n",
        &[(NODE, "/0/0/1")],
    )
}

#[test]
fn a_flattened_cell_beside_it_hides_no_break() -> Result<(), Error> {
    let mut table = row(&[
        json!([text("a"), soft(), text("b"), hard(), text("c")]),
        json!([]),
    ]);
    let paragraphs = [text("a"), text("b")].map(|node| block("paragraph", &json!([node])));
    table["children"][0]["children"][0]["children"][1]["children"] = json!(paragraphs);
    check(
        &[table],
        "| a b\\ | a b |\n+ c | |\n",
        &[(NODE, "/0/0/0/0/0/1"), (NODE, "/0/0/0/1")],
    )
}

#[test]
fn a_break_in_an_unwritten_slot_is_no_loss_of_its_own() -> Result<(), Error> {
    let lost = extension(&json!([text("a"), soft(), text("b")]), &json!([text("z")]));
    check(
        &[row(&[json!([text("a"), soft(), text("b"), lost])])],
        "| a bz |\n",
        &[(NODE, "/0/0/0/0/0/1"), (NODE, "/0/0/0/0/0/3")],
    )
}
