use super::*;
use serde_json::{Value, json};

fn text(value: &str) -> Value {
    json!({ "type": "text", "value": value })
}

fn mark(kind: &str, children: &[Value]) -> Value {
    json!({ "type": kind, "children": children })
}

fn table(columns: &Value, content: &[Value]) -> Value {
    json!({ "type": "table", "columns": columns, "children": [
        { "type": "table_body", "children": [{ "type": "table_row", "children": [
            { "type": "table_cell", "header": false, "children": [{ "type": "cell_paragraph", "children": content }] }
        ] }] }
    ] })
}

fn write(blocks: &[Value]) -> (String, Vec<String>) {
    let tree = json!({ "type": "document", "astVersion": "3.0", "children": blocks });
    let (source, losses) = write_value(&tree, &Settings::default());
    let reports = losses.into_iter().filter_map(|loss| loss.path).collect();
    (source, reports)
}

fn write_cell(content: &[Value]) -> (String, Vec<String>) {
    write(&[table(&json!([{ "type": "table_column" }]), content)])
}

/// carve#8837, C2-W-088: the space in place of the break makes the percent signs open a comment, which would take the
/// closer of the mark and the text behind it.
#[test]
fn percent_signs_behind_a_lost_break_take_one_escape() {
    let soft = json!({ "type": "soft_break" });
    let content = [mark("emphasis", &[soft, text("%% z")]), text("a")];
    let (source, reports) = write_cell(&content);
    assert_eq!(source, "| {/ \\%% z/}a |\n");
    let at = "/children/0/children/0/children/0/children/0/children/0/children/0/children/0";
    assert_eq!(reports, [at]);
}

/// The blank can stand in any node that writes no mark between it and the percent signs.
#[test]
fn the_blank_before_percent_signs_can_stand_in_another_node() {
    let soft = || json!({ "type": "soft_break" });
    let braced = json!({ "type": "comment", "form": "braced", "value": "c" });
    let pair = json!({ "type": "ruby_pair", "base": [text("%% z")], "annotation": [text("r")] });
    let ruby = json!({ "type": "ruby", "pairs": [pair] });
    let caps = |children: &[Value]| mark("small_caps", children);
    let cases = [
        (
            vec![text("x"), soft(), text("%% z"), soft(), text("%% y")],
            "| /x \\%% z \\%% y/ |\n",
        ),
        (
            vec![caps(&[text("x"), soft()]), text("%% z")],
            "| /x \\%% z/ |\n",
        ),
        (
            vec![text("x"), soft(), caps(&[text("%% z")])],
            "| /x \\%% z/ |\n",
        ),
        (vec![text("x"), soft(), ruby], "| /x \\%% z(r)/ |\n"),
        (
            vec![text("x"), soft(), braced, text("%% z")],
            "| /x {% c %}%% z/ |\n",
        ),
        (
            vec![text("x"), soft(), mark("strong", &[text("%% z")])],
            "| /x *%% z*/ |\n",
        ),
    ];
    for (content, source) in cases {
        assert_eq!(write_cell(&[mark("emphasis", &content)]).0, source);
    }
}

/// A hard break in a note or an extension is written as a no-break space, and the comparison goes on behind it.
#[test]
fn texts_behind_a_hard_break_inside_a_node_take_their_escapes() {
    let hard = || json!({ "type": "hard_break" });
    let pair =
        json!({ "type": "ruby_pair", "base": [text("b")], "annotation": [hard(), text("%% z")] });
    let cases = [
        (
            mark("inline_footnote", &[text("y"), hard(), text("*x*")]),
            "| ^[y\\ \\*x*]a |\n",
        ),
        (
            json!({ "type": "inline_extension", "name": "kbd", "children": [hard(), text("[z](u)")] }),
            "| :kbd[\\ \\[z\\](u)]a |\n",
        ),
        (
            json!({ "type": "ruby", "pairs": [pair] }),
            "| b(\\ \\%% z)a |\n",
        ),
    ];
    for (node, source) in cases {
        assert_eq!(write_cell(&[node, text("a")]).0, source);
    }
    let label = mark("emphasis", &[hard(), text("^[n]")]);
    let kbd = json!({ "type": "inline_extension", "name": "kbd", "children": [text("x"), label] });
    let (source, reports) = write_cell(&[text("%%"), kbd]);
    assert_eq!(source, "| \\%\\%:kbd[x{/\\ \\^\\[n\\]/}] |\n");
    assert_eq!(reports.len(), 1);
}

/// A hard break that loses only its attributes still ends the row, so the text behind the mark is not lost.
#[test]
fn a_hard_break_that_loses_only_its_attributes_still_breaks_the_line() {
    let hard = json!({ "type": "hard_break", "attrs": { "keyValues": [["title", "x"]] } });
    let content = [text("p"), mark("emphasis", &[hard, text("%%")]), text(" q")];
    let (source, reports) = write_cell(&content);
    assert_eq!(source, "| p\\ |\n+ /%%/ q |\n");
    let mark = "/children/0/children/0/children/0/children/0/children/0/children/1";
    assert_eq!(
        reports,
        [mark.to_string(), format!("{mark}/children/0/attrs")]
    );
}

/// carve-rs#6339, C2-W-117: the comment takes `^[n]` and `q`. The report of joined texts read the edges of a spelling
/// that a later round had rejected.
#[test]
fn joined_texts_are_read_from_the_edges_of_the_selected_spelling() {
    let comment = json!({ "type": "comment", "form": "line", "value": "c" });
    let broken = mark("emphasis", &[comment, json!({ "type": "soft_break" })]);
    let content = [text("%% z"), broken, text("^[n]"), text("q")];
    let description = |content: &[Value]| json!({ "type": "definition_description", "children": [table(&json!([]), content)] });
    let list = json!({ "type": "definition_list", "children": [description(&[text("_u_")]), description(&content)] });
    let (source, reports) = write(&[list]);
    assert_eq!(source, ": | \\_u_ |\n: | \\%% z{/ %% c /}^[n]q |\n");
    let cell =
        "/children/0/children/1/children/0/children/0/children/0/children/0/children/0/children";
    for at in [2, 3] {
        assert!(
            reports.contains(&format!("{cell}/{at}/value")),
            "{reports:?}"
        );
    }
}
