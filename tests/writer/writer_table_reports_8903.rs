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
