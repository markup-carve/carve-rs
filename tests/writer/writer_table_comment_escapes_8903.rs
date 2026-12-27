//! C2-W-088: a comment in front of the rows of a table does not keep its cells and its caption from their escapes
//! (carve#8903).
use crate::tree_losses::{FIELD, NODE, block, check, comment, row, text};
use carve::api::Error;
use serde_json::{Value, json};

const COMMENT: (&str, &str) = (NODE, "/0/0");

fn lost_link() -> Value {
    json!({"type": "link", "href": "a b", "children": [text("p")]})
}

fn definition() -> Value {
    json!({"type": "link_reference_definition", "namespace": "link", "key": "k", "href": "/u"})
}

/// A row group of the row `a` behind `comments`.
fn body(comments: &[Value]) -> Value {
    let mut group = row(&[json!([text("a")])])["children"][0].take();
    let mut entries = comments.to_vec();
    entries.push(group["children"][0].take());
    group["children"] = json!(entries);
    group
}

fn table(groups: &[Value], caption: &[Value]) -> Value {
    let caption = block("caption", &json!([block("paragraph", &json!(caption))]));
    json!({"type": "table", "columns": [{"type": "table_column"}], "children": groups, "caption": caption})
}

fn commented(caption: &[Value]) -> Value {
    table(&[comment("line", "c"), body(&[])], caption)
}

#[test]
fn a_caption_keeps_its_escapes_behind_a_comment() -> Result<(), Error> {
    let link = lost_link();
    let first = [COMMENT, (NODE, "/0/caption/0/1")];
    // CC-9434 is the first of these.
    for (value, line) in [
        ("[k][] ", "\\[k][] [p](a b)"),
        ("[k] ", "\\[k] [p](a b)"),
        ("[k][] [k][] ", "\\[k][] \\[k][] [p](a b)"),
        ("[z](y) ", "\\[z](y) [p](a b)"),
        ("*z* x ", "\\*z* x [p](a b)"),
    ] {
        let source = format!("%% c\n| a |\n^ {line}\n\n[k]: /u\n");
        let caption = [text(value), link.clone()];
        check(&[commented(&caption), definition()], &source, &first)?;
    }
    check(
        &[commented(&[link, text(" [k][]")]), definition()],
        "%% c\n| a |\n^ [p](a b) \\[k][]\n\n[k]: /u\n",
        &[COMMENT, (NODE, "/0/caption/0/0")],
    )
}

#[test]
fn a_table_that_loses_its_comment_alone_is_the_one_report() -> Result<(), Error> {
    let caption = [text("[k][] w")];
    let source = "| a |\n^ \\[k]\\[] w\n\n[k]: /u\n";
    check(&[table(&[body(&[])], &caption), definition()], source, &[])?;
    let source = format!("%% c\n{source}");
    // CC-9371
    check(
        &[commented(&caption), definition()],
        &source,
        &[(NODE, "/0")],
    )?;
    // The blank at the end of the comment is lost too.
    let blank = table(&[comment("line", "c "), body(&[])], &caption);
    check(&[blank, definition()], &source, &[COMMENT])
}

#[test]
fn a_cell_keeps_its_escapes_behind_a_comment() -> Result<(), Error> {
    let mut table = row(&[json!([text("[k][] "), lost_link()])]);
    let group = table["children"][0].take();
    table["children"] = json!([comment("line", "c"), group]);
    check(
        &[table, definition()],
        "%% c\n| \\[k][] [p](a b) |\n\n[k]: /u\n",
        &[COMMENT, (NODE, "/0/1/0/0/0/1")],
    )
}

#[test]
fn each_place_of_the_comment_keeps_the_escapes() -> Result<(), Error> {
    let caption = [text("[k][] "), lost_link()];
    let (c, d) = (comment("line", "c"), comment("line", "d"));
    let link = (NODE, "/0/caption/0/1");
    let caption_line = "^ \\[k][] [p](a b)\n\n[k]: /u\n";
    for (groups, rows, comments) in [
        (
            vec![body(std::slice::from_ref(&c))],
            "%% c\n| a |\n",
            &["/0/0/0"][..],
        ),
        (
            vec![c.clone(), body(std::slice::from_ref(&d))],
            "%% c\n%% d\n| a |\n",
            &["/0/0", "/0/1/0"],
        ),
        (
            vec![c.clone(), body(&[]), d.clone()],
            "%% c\n| a |\n%% d\n",
            &["/0/0"],
        ),
    ] {
        let mut losses: Vec<_> = comments.iter().map(|path| (NODE, *path)).collect();
        losses.push(link);
        let source = format!("{rows}{caption_line}");
        check(&[table(&groups, &caption), definition()], &source, &losses)?;
    }
    Ok(())
}

#[test]
fn a_quoted_table_keeps_its_escapes() -> Result<(), Error> {
    let caption = [text("[k][] "), lost_link()];
    let quote = block("block_quote", &json!([commented(&caption)]));
    check(
        &[quote, definition()],
        "> %% c\n> | a |\n> ^ \\[k][] [p](a b)\n\n[k]: /u\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/caption/0/1")],
    )
}

/// CC-9422 and CC-9423: beside another loss in the table the comment is reported, and not the whole table.
#[test]
fn a_comment_is_reported_beside_another_loss_in_the_table() -> Result<(), Error> {
    let blank = |value: &str| {
        let group = row(&[json!([text(value)])])["children"][0].take();
        table(&[comment("line", "c"), group], &[text("w")])
    };
    let value = (FIELD, "/0/1/0/0/0/0/value");
    check(&[blank(" a")], "%% c\n|  a |\n^ w\n", &[COMMENT, value])?;
    let mut classed = blank("a");
    let cell = "/children/1/children/0/children/0";
    if let Some(cell) = classed.pointer_mut(cell) {
        cell["attrs"] = json!({"classes": ["a b"]});
    }
    check(
        &[classed],
        "%% c\n|{class=\"a b\"} a |\n^ w\n",
        &[COMMENT, (FIELD, "/0/1/0/0/attrs")],
    )
}
