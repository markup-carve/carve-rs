//! The marks of a written row that its source lost (carve#8942).
use super::{WrittenRow, lone_marks};
use crate::view::V;
use crate::write::spans::RowSlot;
use Cell::{Code, Mark, Tag, TagAndText, Text};
use serde_json::json;

#[derive(Clone, Copy)]
enum Cell {
    /// The `<` of a column span.
    Mark,
    Text(&'static str),
    Code(&'static str),
    Tag(&'static str),
    TagAndText(&'static str, &'static str),
}

/// The indexes of the marks of the cells `row` that the cells `read` lost.
fn lost(row: &[Cell], read: &[Cell]) -> Vec<usize> {
    let form = |cell: &Cell| {
        let children = match cell {
            Mark => {
                return json!({"type": "table_cell", "header": false, "span": "colspan", "children": []});
            }
            Text(value) => json!([{"type": "text", "value": value}]),
            Code(value) => json!([{"type": "code", "value": value}]),
            Tag(name) => json!([{"type": "tag", "name": name}]),
            TagAndText(name, value) => {
                json!([{"type": "tag", "name": name}, {"type": "text", "value": value}])
            }
        };
        let content = json!([{"type": "cell_paragraph", "children": children}]);
        json!({"type": "table_cell", "header": false, "children": content})
    };
    let slots: Vec<_> = (0..row.len()).map(RowSlot::Cell).collect();
    let cells: Vec<_> = row.iter().map(form).collect();
    let row = json!({"type": "table_row", "children": cells});
    let row = WrittenRow::of(V::Json(&row), &slots);
    let read: Vec<_> = read.iter().map(form).collect();
    let read: Vec<_> = read.iter().map(V::Json).collect();
    let standing = row.standing(&read);
    let marks = row.marks.iter().map(|mark| mark.slot);
    marks
        .filter(|at| standing.get(*at) == Some(&false))
        .collect()
}

#[test]
fn a_join_that_lost_as_many_pipes_hides_no_mark() {
    let row = [
        Tag("a|b"),
        Text("b"),
        Text("z"),
        Mark,
        Text("a"),
        Mark,
        Text("x"),
    ];
    let read = [Code("q"), Text("z"), Mark, Code("a | < | x")];
    assert_eq!(lost(&row, &read), [5]);
}

#[test]
fn a_mark_that_a_split_cell_adds_is_none_of_the_row() {
    let row = [Tag("a|<|c"), Text("a"), Mark, Text("b")];
    let read = [Tag("a"), Mark, Text("c"), Code("a | < | b")];
    assert_eq!(lost(&row, &read), [2]);
    let row = [Text("z"), Text("a"), Tag("q|<"), Mark, Tag("a|<|b")];
    let read = [Text("z"), Code("a | < | x"), Tag("a"), Mark, Text("b")];
    assert_eq!(lost(&row, &read), [3]);
}

#[test]
fn the_marks_beside_a_split_cell_stand() {
    let row = [Text("a"), Mark, Tag("a|b"), Mark, Mark, Text("z")];
    let read = [Text("a"), Mark, Tag("a"), Text("b"), Mark, Mark, Text("z")];
    assert!(lost(&row, &read).is_empty());
    let row = [Text("a"), Mark, Tag("a|<|<|b"), Text("z"), Mark, Text("b")];
    let read = [Text("a"), Mark, Tag("a"), Mark, Text("z"), Mark, Text("b")];
    assert!(lost(&row, &read).is_empty());
}

#[test]
fn the_marks_of_a_joined_head_row_count() {
    let row = [Text("z"), Mark, Text("a"), Mark, Text("b"), Mark, Text("x")];
    let read = [Text("z"), Mark, Code("a |= < |= b"), Mark, Text("x")];
    assert_eq!(lost(&row, &read), [3]);
}

#[test]
fn a_cell_that_adds_a_mark_hides_none_that_another_one_loses() {
    for added in [" <", "\t<", "=<", "= <"] {
        let first = [Text("z"), TagAndText("a|<", " b"), Text("a"), Mark, Mark];
        let row = [&first[..], &[Text("b"), TagAndText("a|", added)]].concat();
        let joined = Code("a | < | < | b");
        let read = [Text("z"), Tag("a"), Text("< b"), joined, Text("#a"), Mark];
        assert_eq!(lost(&row, &read), [3, 4]);
    }
}

#[test]
fn a_mark_in_a_text_stands_alone_between_pipes() {
    let marks = [
        "a | < | b",
        "<",
        "\t<",
        "=<",
        "a |= < |= b",
        r"a \| \< \| b",
    ];
    for text in marks {
        assert_eq!(lone_marks(text), 1, "{text:?}");
    }
    for text in ["x < y | w", "a | <b", "a |", "", r"<\"] {
        assert_eq!(lone_marks(text), 0, "{text:?}");
    }
    assert_eq!(lone_marks("| < | < | r"), 2);
}

/// The name of the tag holds a `<` that its source does not, and the last text holds one in both.
#[test]
fn equal_cells_at_the_ends_of_a_row_keep_their_marks() {
    let row = [Tag("<"), Text("z"), Mark, Text(" <")];
    assert!(lost(&row, &[Text("#<"), Text("z"), Mark, Text(" <")]).is_empty());
    let row = [Text("a"), Mark, Text("b"), Mark, Text("c")];
    assert_eq!(lost(&row, &[Text("a"), Mark, Code("b | < | c")]), [3]);
    assert_eq!(lost(&row, &[Code("a | < | b"), Mark, Text("c")]), [1]);
}
