use super::*;
use serde_json::{Value, json};

fn text(value: &str) -> Value {
    json!({ "type": "text", "value": value })
}

fn table(row: &[Value], rows: usize) -> Value {
    let columns = vec![json!({ "type": "table_column" }); row.len()];
    let cell = |content: &Value| {
        json!({ "type": "table_cell", "header": false,
            "children": [{ "type": "cell_paragraph", "children": content }] })
    };
    let cells: Vec<_> = row.iter().map(cell).collect();
    let rows = vec![json!({ "type": "table_row", "children": cells }); rows];
    json!({ "type": "document", "astVersion": "3.0", "children": [
        { "type": "table", "columns": columns, "children": [{ "type": "table_body", "children": rows }] }
    ] })
}

/// The source, the reports and the parses of the repair.
fn write(tree: &Value) -> (String, Vec<String>, usize) {
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let (source, losses) = write_value(tree, &Settings::default());
    let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
    let reports = losses.iter().map(|loss| format!("{loss:?}")).collect();
    (source, reports, parses)
}

/// carve-rs#6334: no spelling gives the break back, so the group takes the three candidates of one write, with no
/// fallback behind them and no second write.
#[test]
fn a_soft_break_in_a_cell_takes_no_plain_fallback() {
    let broken = json!([text("some *b*"), { "type": "soft_break" }, text("words")]);
    let (source, losses, parses) = write(&table(&[broken, json!([text("and [a](u) more")])], 3));
    assert_eq!(
        source,
        "| some \\*b* words | and \\[a](u) more |\n".repeat(3)
    );
    assert_eq!(losses.len(), 3, "{losses:?}");
    assert_eq!(parses, 3);
}

/// C2-W-022: the no-break space before the break misses only a line end, so the fallback still escapes the texts.
#[test]
fn a_no_break_space_before_the_break_keeps_the_fallback() {
    let row = [
        json!([text("a")]),
        json!([{ "type": "non_breaking_space" }, { "type": "soft_break" }, text("b")]),
    ];
    let mut tree = table(&row, 1);
    let other = table(&[json!([text("`")]), json!([text("[[]()`")])], 1);
    let at = "/children/0/children/0/children";
    if let (Some(rows), Some(other)) = (tree.pointer_mut(at), other.pointer(at)) {
        let more = other.as_array().cloned().unwrap_or_default();
        rows.as_array_mut()
            .into_iter()
            .for_each(|rows| rows.extend(more.clone()));
    }
    let (source, _, _) = write(&tree);
    assert_eq!(source.lines().nth(1), Some("| \\` | \\[\\[\\]\\(\\)\\` |"));
}

/// C2-L-021: behind a line comment the row ends and the reader gives the break back, so the fallback stays.
#[test]
fn a_break_behind_a_line_comment_is_no_unreadable_break() {
    let is_unreadable = |content: Value| {
        let tree = table(&[content], 1);
        let pool = Pool::new();
        let mut w = Writer::new(&pool, false);
        write_document(&mut w, V::Json(&tree));
        check::holds_unreadable_break(&w, node::children(V::Json(&tree)))
    };
    let comment = json!({ "type": "comment", "form": "line", "value": "c" });
    let soft = json!({ "type": "soft_break" });
    assert!(is_unreadable(json!([text("a"), soft, text("b")])));
    assert!(!is_unreadable(json!([text("a"), comment, soft, text("b")])));
    assert!(!is_unreadable(json!([text("a"), soft, text("b\r")])));
    let space = json!({ "type": "non_breaking_space" });
    assert!(!is_unreadable(json!([text("a"), space, soft, text("b")])));
    assert!(!is_unreadable(json!([text("a b")])));
}

/// C2-W-117: the comment in the second part of the split mark takes both texts behind it. Which part the report read
/// hung on the addresses of the parts, so it named one or both.
#[test]
fn the_parts_of_a_split_mark_are_read_in_order() {
    let mark = json!({ "type": "strong", "children": [
        text("`c"), { "type": "hard_break" }, { "type": "comment", "form": "line", "value": "c" }
    ] });
    let tree = table(&[json!([mark, text("- i"), text("a")])], 1);
    let cell = "/children/0/children/0/children/0/children/0/children/0/children";
    let mut held = Vec::new();
    for size in 0..40 {
        held.push(vec![0_u8; size * 24]);
        let (source, losses) = write_value(&tree, &Settings::default());
        assert_eq!(source, "| *`c*\\ |\n+ {* %% c*}- ia |\n");
        let paths: Vec<_> = losses.iter().filter_map(|loss| loss.path.clone()).collect();
        for text in [1, 2] {
            assert!(paths.contains(&format!("{cell}/{text}/value")), "{paths:?}");
        }
    }
}
