//! C2-B-067, C2-L-035, C2-W-088 (carve#8801): the lines of a description list that no term opens are found where a cell
//! writes a soft break as a space, behind a code block with the same line, and behind a line comment that a term gives up.
use crate::tree_losses::{FIELD, NODE, block, check, comment, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

const LIST: (&str, &str) = (NODE, "/0");

fn paragraph(children: &[Value]) -> Value {
    block("paragraph", &json!(children))
}

fn described(blocks: &[Value]) -> Value {
    block("definition_description", &json!(blocks))
}

fn quoted(blocks: &[Value]) -> Value {
    described(&[json!({"type": "block_quote", "children": blocks})])
}

fn list(entries: &[Value]) -> Value {
    block("definition_list", &json!(entries))
}

fn cell(children: &[Value]) -> Value {
    let content = block("cell_paragraph", &json!(children));
    json!({"type": "table_cell", "header": false, "children": [content]})
}

fn table(rows: &[Vec<Value>]) -> Value {
    let columns = vec![json!({"type": "table_column"}); rows[0].len()];
    let rows: Vec<_> = (rows.iter())
        .map(|cells| block("table_row", &json!(cells)))
        .collect();
    let body = block("table_body", &json!(rows));
    json!({"type": "table", "columns": columns, "children": [body]})
}

fn bullets(items: &[Value]) -> Value {
    let marker = json!({"kind": "bullet", "char": "-"});
    let items: Vec<_> = (items.iter())
        .map(|item| block("list_item", &json!([item])))
        .collect();
    json!({"type": "list", "marker": marker, "spacing": "tight", "children": items})
}

fn commented_term(more: &[Value]) -> Value {
    let mut children = vec![text("a"), soft(), soft(), comment("line", "c")];
    children.extend_from_slice(more);
    block("definition_term", &json!(children))
}

#[test]
fn a_soft_break_in_a_cell_keeps_the_escapes_around_it() -> Result<(), Error> {
    let broken = "/0/0/0/0/0/0/0/1";
    let one = table(&[vec![cell(&[text("*x*"), soft(), text("y")])]]);
    let lost = [LIST, (NODE, broken)];
    check(&[list(&[described(&[one])])], ": | \\*x* y |\n", &lost)?;
    let row = vec![
        cell(&[text("a"), soft(), text("*b*")]),
        cell(&[text("*c*")]),
    ];
    let two = list(&[described(&[table(&[row])])]);
    check(&[two], ": | a \\*b* | \\*c* |\n", &lost)?;
    let plain = table(&[vec![cell(&[text("a"), soft(), text("*b*")])]]);
    check(&[plain], "| a \\*b* |\n", &[(NODE, "/0/0/0/0/0/1")])
}

#[test]
fn nine_such_cells_do_not_end_the_search() -> Result<(), Error> {
    let rows = vec![vec![cell(&[text("*x*"), soft(), text("y")])]; 9];
    let behind = described(&[paragraph(&[text("*b*")])]);
    let source = format!(": {}\n: \\*b*\n", ["| \\*x* y |"; 9].join("\n  "));
    let paths: Vec<_> = (0..9).map(|row| format!("/0/0/0/0/{row}/0/0/1")).collect();
    let mut lost = vec![LIST];
    lost.extend(paths.iter().map(|path| (NODE, path.as_str())));
    check(
        &[list(&[described(&[table(&rows)]), behind])],
        &source,
        &lost,
    )
}

#[test]
fn the_content_of_a_cell_across_rows_is_found() -> Result<(), Error> {
    let broken = [
        text("- i"),
        json!({"type": "hard_break"}),
        text("a"),
        soft(),
        text("*b*"),
    ];
    let row = vec![cell(&broken), cell(&[text("*c*")])];
    let blocks = [paragraph(&[text("x")]), table(&[row])];
    let source = ": x\n\n  | - i\\ | \\*c* |\n  + a \\*b* | |\n";
    check(
        &[list(&[described(&blocks)])],
        source,
        &[LIST, (NODE, "/0/0/1/0/0/0/0/3")],
    )
}

#[test]
fn a_block_without_inlines_is_not_the_text_below_it() -> Result<(), Error> {
    let above = [
        (
            json!({"type": "code_block", "value": "*b*\n"}),
            "```\n  *b*\n  ```",
        ),
        (
            json!({"type": "raw_block", "format": "html", "value": "*b*\n"}),
            "```=html\n  *b*\n  ```",
        ),
        (comment("block", "*b*"), "%%%\n  *b*\n  %%%"),
        (comment("line", "*b*"), "%% *b*"),
    ];
    for (at, (verbatim, lines)) in above.into_iter().enumerate() {
        let blocks = [
            bullets(&[paragraph(&[text("q")])]),
            verbatim,
            paragraph(&[text("*b*")]),
        ];
        let source = format!(": - q\n\n  {lines}\n\n  \\*b*\n");
        // The list above a line comment has a loss of its own.
        let lost = [LIST, (NODE, "/0/0/1")];
        let lost = if at == 3 { &lost[..] } else { &lost[..1] };
        check(&[list(&[described(&blocks)])], &source, lost)?;
    }
    Ok(())
}

#[test]
fn a_line_comment_behind_a_blank_line_of_a_term_keeps_the_list_open() -> Result<(), Error> {
    let lost = [(NODE, "/0/0/2"), (NODE, "/0/0/3")];
    let behind = paragraph(&[text("*z*")]);
    let entries = [
        commented_term(&[]),
        described(std::slice::from_ref(&behind)),
    ];
    check(&[list(&entries)], ":: a\n\n%% c\n: \\*z*\n", &lost)?;
    let alone = [list(&[commented_term(&[])]), behind];
    check(&alone, ":: a\n\n%% c\n\n\\*z*\n", &lost)?;
    let items = bullets(&[paragraph(&[soft(), text("b")]), paragraph(&[text("*z*")])]);
    let entries = [commented_term(&[]), described(&[items])];
    let more = [lost[0], lost[1], (NODE, "/0/1/0/0/0/0")];
    check(
        &[list(&entries)],
        ":: a\n\n%% c\n: -\n    b\n  - \\*z*\n",
        &more,
    )
}

#[test]
fn a_bare_marker_behind_the_comment_of_a_term_ends_the_list() -> Result<(), Error> {
    let blank = described(&[paragraph(&[soft(), text("*z*")])]);
    let lost = [(NODE, "/0/0/2"), (NODE, "/0/0/3"), (NODE, "/0/1")];
    let entries = [commented_term(&[]), blank];
    check(&[list(&entries)], ":: a\n\n%% c\n:\n  \\*z*\n", &lost)
}

#[test]
fn a_term_that_opens_the_list_again_reports_its_comment() -> Result<(), Error> {
    let code = json!({"type": "code_block", "value": "q\n"});
    let first = described(&[paragraph(&[text("q")]), code]);
    let entries = [
        first,
        commented_term(&[]),
        described(&[paragraph(&[text("z")])]),
    ];
    let source = ": q\n\n  ```\n  q\n  ```\n:: a\n\n%% c\n: z\n";
    let lost = [LIST, (NODE, "/0/1/2"), (NODE, "/0/1/3")];
    check(&[list(&entries)], source, &lost)
}

#[test]
fn blank_code_blocks_do_not_end_the_search() -> Result<(), Error> {
    let mut blocks = vec![bullets(&[paragraph(&[text("q")])])];
    blocks.extend(vec![json!({"type": "code_block", "value": "\n"}); 9]);
    blocks.push(paragraph(&[text("*b*")]));
    let source = format!(": - q\n{}\n  \\*b*\n", "\n  ```\n\n  ```\n".repeat(9));
    check(&[list(&[described(&blocks)])], &source, &[LIST])
}

/// The comparison asks for no change here, but a comment mark in the text still takes its escape.
#[test]
fn a_comment_mark_behind_a_node_over_a_blank_line_keeps_its_escape() -> Result<(), Error> {
    let value = "x\n\ny";
    let rows = [
        (
            json!({"type": "math", "display": false, "value": value}),
            "$`x\n\n  y`",
            vec![LIST],
        ),
        (
            json!({"type": "code", "value": value}),
            "`x  y`",
            vec![LIST, (FIELD, "/0/0/1/0/value")],
        ),
    ];
    for (node, spelled, losses) in rows {
        let blocks = [
            bullets(&[paragraph(&[text("q")])]),
            paragraph(&[node, text(" a %% c")]),
        ];
        let source = format!(": - q\n\n  {spelled} a \\%% c\n");
        check(&[list(&[described(&blocks)])], &source, &losses)?;
    }
    Ok(())
}

/// A node that is spelled with a line end stands in its cell with a space, and its comparison cannot go on by lines.
#[test]
fn a_line_end_in_a_node_of_a_cell_does_not_hide_the_texts_behind_it() -> Result<(), Error> {
    let strong = |children: Value| json!({"type": "strong", "children": children});
    let strong_text = "/0/0/0/0/0/0/1/0/0/0/value";
    let nodes = [
        (
            strong(json!([text("x"), soft(), text("y")])),
            "*x y*",
            Some((NODE, "/0/0/0/0/0/0/1/0/0/1")),
        ),
        (
            strong(json!([text("x\ny")])),
            "*x y*",
            Some((FIELD, strong_text)),
        ),
        (
            json!({"type": "image", "src": "u", "alt": "x\ny"}),
            "![x y](u)",
            None,
        ),
    ];
    for (node, spelled, loss) in nodes {
        let row = table(&[vec![cell(&[text("`c")]), cell(&[node])]]);
        let texts = ["`c", "*b*", "`c"].map(|value| paragraph(&[text(value)]));
        let source = format!(": > | \\`c | {spelled} |\n: > \\`c\n  >\n  > \\*b*\n  >\n  > `c\n");
        let lost: Vec<_> = std::iter::once(LIST).chain(loss).collect();
        check(&[list(&[quoted(&[row]), quoted(&texts)])], &source, &lost)?;
    }
    Ok(())
}

#[test]
fn a_lost_break_in_a_cell_does_not_hide_the_texts_behind_it() -> Result<(), Error> {
    let caps =
        json!({"type": "small_caps", "children": [soft(), text("q"), {"type": "hard_break"}]});
    let row = table(&[vec![cell(&[caps, text("a *c* d")])]]);
    let caps = "/0/0/0/0/0/0/0/0";
    let lost = [LIST, (NODE, caps), (NODE, "/0/0/0/0/0/0/0/0/0")];
    let source = ": |  q\\ |\n  + a \\*c* d |\n";
    check(&[list(&[described(&[row])])], source, &lost)?;
    let row = table(&[vec![cell(&[comment("line", "c"), soft(), text("k")])]]);
    let blocks = [row, paragraph(&[text("[a](u)")])];
    let lost = [
        LIST,
        (FIELD, "/0/0/0/0/0/0/0/0/0/value"),
        (NODE, "/0/0/0/0/0/0/0/0/1"),
        (FIELD, "/0/0/0/0/0/0/0/0/2/value"),
    ];
    let source = ": > | %% c k |\n  >\n  > \\[a](u)\n";
    check(&[list(&[quoted(&blocks)])], source, &lost)
}
