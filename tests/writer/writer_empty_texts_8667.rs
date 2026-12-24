//! Empty texts and soft breaks that end or fill the content of a leaf block (carve#8667).
use crate::tree_losses::{FIELD, NODE, block, check, comment, hard, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

fn heading(children: &Value) -> Value {
    json!({"type": "heading", "level": 1, "children": children})
}

fn z() -> Value {
    block("paragraph", &json!([text("z")]))
}

/// C2-W-117: a marker without content reads back as text, so the block is left out.
#[test]
fn a_block_with_only_empty_content_is_left_out() -> Result<(), Error> {
    let small = block("small_caps", &json!([text("")]));
    for content in [
        json!([text("")]),
        json!([soft()]),
        json!([text(""), soft(), text("")]),
        json!([small]),
        json!([block("strong", &json!([]))]),
    ] {
        check(&[heading(&content), z()], "z\n", &[(NODE, "/0")])?;
        let list = json!([
            block("definition_term", &content),
            block("definition_description", &json!([z()]))
        ]);
        check(
            &[block("definition_list", &list)],
            ": z\n",
            &[(NODE, "/0"), (NODE, "/0/0")],
        )?;
    }
    let quote = block("block_quote", &json!([heading(&json!([text("")])), z()]));
    check(&[quote], "> z\n", &[(NODE, "/0/0")])
}

/// C2-W-020: one blank line stands behind the block, and each node that is gone is reported.
#[test]
fn a_break_at_the_end_leaves_no_second_blank_line() -> Result<(), Error> {
    let a = text("a");
    let gone = |nodes: &[&'static str]| nodes.iter().map(|n| (NODE, *n)).collect::<Vec<_>>();
    for (content, source, losses) in [
        (json!([a, hard(), text("")]), "a\\\n\nz\n", gone(&["/0/2"])),
        (json!([a, hard(), soft()]), "a\\\n\nz\n", gone(&["/0/2"])),
        (json!([a, soft()]), "a\n\nz\n", gone(&["/0/1"])),
        (
            json!([a, soft(), soft()]),
            "a\n\nz\n",
            gone(&["/0/1", "/0/2"]),
        ),
        (
            json!([a, soft(), text("")]),
            "a\n\nz\n",
            gone(&["/0/1", "/0/2"]),
        ),
        (
            json!([a, block("small_caps", &json!([soft()]))]),
            "a\n\nz\n",
            gone(&["/0/1", "/0/1/0"]),
        ),
    ] {
        check(&[block("paragraph", &content), z()], source, &losses)?;
        check(&[heading(&content), z()], &format!("= {source}"), &losses)?;
    }
    Ok(())
}

/// C2-I-024: a backslash before the text that a comment takes would only change the comment.
#[test]
fn a_text_that_a_comment_takes_is_written_bare() -> Result<(), Error> {
    let content = json!([block("strong", &json!([comment("line", "x")])), text("*a")]);
    check(
        &[block("paragraph", &content)],
        "{* %% x*}*a\n",
        &[
            (NODE, "/0/0"),
            (FIELD, "/0/0/0/value"),
            (FIELD, "/0/1/value"),
        ],
    )
}
