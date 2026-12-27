//! C2-W-117: a table with a comment in front of its rows, or with no row at all, is reported wherever it stands
//! (carve#8903).
use crate::tree_losses::{FIELD, NODE, block, check, comment, row, text};
use carve::api::Error;
use serde_json::{Value, json};

const EMPTY: &str = "{table}\n```csv\n```\n";

fn table(entries: &[Value]) -> Value {
    json!({"type": "table", "columns": [{"type": "table_column"}], "children": entries})
}

fn quoted(source: &str) -> String {
    source.lines().fold(String::new(), |out, line| {
        out + format!("> {line}").trim_end() + "\n"
    })
}

/// C2-L-036, C2-W-066: only the delimited form spells a table without rows.
#[test]
fn a_table_without_rows_is_delimited_beside_comments() -> Result<(), Error> {
    let columns = (FIELD, "/0/columns");
    check(
        &[table(&[comment("line", "c")])],
        EMPTY,
        &[columns, (NODE, "/0/0")],
    )?;
    let head = block("table_head", &json!([comment("line", "c")]));
    check(
        &[table(&[head])],
        EMPTY,
        &[columns, (NODE, "/0/0"), (NODE, "/0/0/0")],
    )?;
    let mut captioned = table(&[comment("line", "c")]);
    captioned["caption"] = block("caption", &json!([block("paragraph", &json!([text("w")]))]));
    check(
        &[captioned],
        &format!("{EMPTY}^ w\n"),
        &[columns, (NODE, "/0/0")],
    )
}

#[test]
fn each_table_without_rows_is_reported() -> Result<(), Error> {
    let head = block("table_head", &json!([comment("line", "c")]));
    let tables = json!([table(&[comment("line", "d")]), table(&[head])]);
    check(
        &[block("block_quote", &tables)],
        &quoted(&format!("{EMPTY}\n{EMPTY}")),
        &[
            (FIELD, "/0/0/columns"),
            (NODE, "/0/0/0"),
            (FIELD, "/0/1/columns"),
            (NODE, "/0/1/0"),
            (NODE, "/0/1/0/0"),
        ],
    )
}

/// The comparison stops at the braced comment, which reads back as a paragraph.
#[test]
fn a_commented_table_is_reported_behind_a_lost_block() -> Result<(), Error> {
    let commented = || {
        let mut table = row(&[json!([text("a")])]);
        let body = table["children"][0].take();
        table["children"] = json!([comment("line", "c"), body]);
        table
    };
    let braced = comment("braced", "c");
    let inner = block("block_quote", &json!([commented()]));
    check(
        &[block("block_quote", &json!([braced.clone(), inner]))],
        "> {% c %}\n>\n> > %% c\n> > | a |\n",
        &[(NODE, "/0/0"), (NODE, "/0/1/0")],
    )?;
    let list = |children: &Value| {
        json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight",
            "children": [block("list_item", children)]})
    };
    let escaped = block("paragraph", &json!([text("*a*")]));
    check(
        &[list(&json!([escaped, braced, list(&json!([commented()]))]))],
        "- \\*a*\n\n  {% c %}\n\n  - %% c\n    | a |\n",
        &[(NODE, "/0/0/1"), (NODE, "/0/0/2/0/0")],
    )
}

/// `inner` in a quote, behind a braced comment at which the comparison stops.
fn unread(inner: &Value) -> Value {
    let quote = block("block_quote", &json!([inner]));
    block("block_quote", &json!([comment("braced", "c"), quote]))
}

/// The columns and the fields of a body are reported where the comparison does not reach the table.
#[test]
fn a_table_without_rows_is_reported_behind_a_lost_block() -> Result<(), Error> {
    let mut body = block("table_body", &json!([]));
    body["lang"] = json!("fr");
    body["dir"] = json!("rtl");
    let losses = [
        (FIELD, "/0/columns"),
        (FIELD, "/0/0/dir"),
        (FIELD, "/0/0/lang"),
    ];
    let source = "{table body-rows=0}\n```csv\n```\n";
    check(&[table(&[body.clone()])], source, &losses)?;
    check(
        &[unread(&table(&[body]))],
        &format!("> {{% c %}}\n>\n{}", quoted(&quoted(source))),
        &[
            (NODE, "/0/0"),
            (FIELD, "/0/1/0/columns"),
            (FIELD, "/0/1/0/0/dir"),
            (FIELD, "/0/1/0/0/lang"),
        ],
    )
}

/// The report of the columns adds no escape to the caption.
#[test]
fn the_caption_of_a_table_without_rows_keeps_its_escapes() -> Result<(), Error> {
    let mut table = table(&[block("table_head", &json!([]))]);
    let caption = block("paragraph", &json!([text(":a:")]));
    table["caption"] = block("caption", &json!([caption]));
    check(
        &[table],
        &format!("{EMPTY}^ \\:a:\n"),
        &[(FIELD, "/0/columns"), (NODE, "/0/0")],
    )
}

/// The parse holds the bodies only, so no body is compared with the one behind it.
#[test]
fn the_bodies_behind_an_unwritten_group_keep_their_header_columns() -> Result<(), Error> {
    let body = |columns: u32| {
        let mut body = block("table_body", &json!([]));
        body["rowHeadColumns"] = json!(columns);
        body
    };
    for unwritten in [comment("line", "c"), block("table_head", &json!([]))] {
        check(
            &[table(&[unwritten, body(1), body(2)])],
            "{table body-rows=0,0 body-header-cols=1,2}\n```csv\n```\n",
            &[(FIELD, "/0/columns"), (NODE, "/0/0")],
        )?;
    }
    Ok(())
}

/// A comment that no line comment holds is the loss, whether or not the comparison reaches its table.
#[test]
fn a_changed_comment_is_reported_behind_a_lost_block() -> Result<(), Error> {
    let mut attributed = comment("line", "c");
    attributed["attrs"] = json!({"classes": ["x"]});
    let mut in_french = comment("line", "c");
    in_french["lang"] = json!("fr");
    let changed = [
        (in_french, "%% c"),
        (comment("line", "c\r"), "%% c\r"),
        (comment("braced", "c"), "%% c"),
        (attributed, "%% c"),
    ];
    for (entry, line) in changed {
        let mut table = row(&[json!([text("a")])]);
        let body = table["children"][0].take();
        table["children"] = json!([entry, body]);
        check(
            &[table.clone()],
            &format!("{line}\n| a |\n"),
            &[(NODE, "/0/0")],
        )?;
        check(
            &[unread(&table)],
            &format!("> {{% c %}}\n>\n> > {line}\n> > | a |\n"),
            &[(NODE, "/0/0"), (NODE, "/0/1/0/0")],
        )?;
    }
    Ok(())
}

/// Such a comment reads back as it is, in front of the table.
#[test]
fn a_table_is_reported_for_a_comment_with_a_carriage_return_in_it() -> Result<(), Error> {
    let mut table = row(&[json!([text("a")])]);
    let body = table["children"][0].take();
    table["children"] = json!([comment("line", "a\rb"), body]);
    check(&[table], "%% a\rb\n| a |\n", &[(NODE, "/0")])
}
