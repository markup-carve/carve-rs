//! C2-B-211, C2-B-212, C2-B-227: a column list with an empty entry is invalid as a whole, so the
//! writer leaves it out and reports the lost columns.
use crate::tree_losses::{FIELD, check, row, text};
use carve::api::{Error, ImportOptions, import_document};
use serde_json::{Value, json};

const COLUMNS: (&str, &str) = (FIELD, "/0/columns");

/// A pipe table of one row with the fields of `columns`.
fn table(columns: &[Value]) -> Value {
    let cells = vec![json!([text("a")]); columns.len()];
    let mut table = row(&cells);
    for (at, fields) in columns.iter().enumerate() {
        table["columns"][at] = fields.clone();
        table["columns"][at]["type"] = json!("table_column");
    }
    table
}

#[test]
fn a_list_with_an_empty_entry_is_left_out() -> Result<(), Error> {
    for (key, value) in [
        ("align", json!("right")),
        ("valign", json!("top")),
        ("width", json!(0.3)),
    ] {
        let set = json!({key: value});
        check(
            &[table(&[json!({}), set.clone()])],
            "| a | a |\n",
            &[COLUMNS],
        )?;
        check(
            &[table(&[set.clone(), json!({}), set])],
            "| a | a | a |\n",
            &[COLUMNS],
        )?;
    }
    Ok(())
}

#[test]
fn the_other_lists_stay() -> Result<(), Error> {
    let columns = [
        json!({"align": "left"}),
        json!({"align": "right", "valign": "top", "width": 0.3}),
        json!({}),
    ];
    check(
        &[table(&columns)],
        "{aligns=left,right}\n| a | a | a |\n",
        &[COLUMNS],
    )
}

#[test]
fn a_baseline_in_front_of_a_valign_leaves_the_list_out() -> Result<(), Error> {
    let columns = [json!({"valign": "baseline"}), json!({"valign": "top"})];
    check(
        &[table(&columns)],
        "| a | a |\n",
        &[COLUMNS, (FIELD, "/0/columns/0/valign")],
    )
}

#[test]
fn a_kept_key_stays_where_the_list_is_left_out() -> Result<(), Error> {
    let mut table = table(&[json!({}), json!({"align": "right"})]);
    table["attrs"] = json!({"keyValues": [["aligns", "x"]]});
    check(&[table], "{aligns=x}\n| a | a |\n", &[COLUMNS])
}

#[test]
fn a_delimited_table_leaves_the_list_out() -> Result<(), Error> {
    let columns = json!([{"type": "table_column"}, {"type": "table_column", "width": 0.3}]);
    let table = json!({"type": "table", "columns": columns, "children": []});
    check(&[table], "{table}\n```csv\n```\n", &[COLUMNS])
}

#[test]
fn an_imported_width_behind_a_column_without_one_adds_no_text() -> Result<(), Error> {
    let html = "<table><colgroup><col><col style=\"width:30%\"></colgroup>\
        <tr><th>a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table>";
    let imported = import_document(html, &ImportOptions::default())?;
    let found: Vec<_> = imported
        .diagnostics
        .iter()
        .map(|entry| {
            (
                entry.code.to_string(),
                entry.path.clone().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(imported.source, "|= a |= b |\n| 1 | 2 |\n");
    assert_eq!(
        found,
        [(FIELD.to_string(), "/children/0/columns".to_string())]
    );
    Ok(())
}
