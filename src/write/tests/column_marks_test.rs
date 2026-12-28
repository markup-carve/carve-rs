//! The marks of a written row that its source lost (carve#8942).
use super::{WrittenRow, lone_marks};
use crate::view::V;
use crate::write::spans::RowSlot;
use serde_json::{Value, json};

fn cell(children: &Value) -> Value {
    json!({"type": "table_cell", "header": false, "children": [{"type": "cell_paragraph", "children": children}]})
}

fn code(value: &str) -> Value {
    cell(&json!([{"type": "code", "value": value}]))
}

fn tag(name: &str) -> Value {
    cell(&json!([{"type": "tag", "name": name}]))
}

/// The cells `values`: a mark for `<`, and a text for each other value.
fn cells<const N: usize>(values: [&str; N]) -> [Value; N] {
    values.map(|value| match value {
        "<" => json!({"type": "table_cell", "header": false, "span": "colspan", "children": []}),
        _ => cell(&json!([{"type": "text", "value": value}])),
    })
}

/// The indexes of the marks of the cells `row` that the cells `read` lost.
fn lost(row: &[Value], read: &[Value]) -> Vec<usize> {
    let row = json!({"type": "table_row", "children": row});
    let slots = row["children"].as_array().map_or(0, Vec::len);
    let slots: Vec<_> = (0..slots).map(RowSlot::Cell).collect();
    let row = WrittenRow::of(V::Json(&row), &slots);
    let read: Vec<_> = read.iter().map(V::Json).collect();
    let standing = row.standing(&read);
    let marks = row.marks.iter().map(|mark| mark.slot);
    marks
        .filter(|at| standing.get(*at) == Some(&false))
        .collect()
}

#[test]
fn a_join_that_lost_as_many_pipes_hides_no_mark() {
    let [b, z, mark, a, x] = cells(["b", "z", "<", "a", "x"]);
    let row = [tag("a|b"), b, z.clone(), mark.clone(), a, mark.clone(), x];
    let read = [code("q"), z, mark, code("a | < | x")];
    assert_eq!(lost(&row, &read), [5]);
}

#[test]
fn a_mark_that_a_split_cell_adds_is_none_of_the_row() {
    let [a, mark, b, c, z] = cells(["a", "<", "b", "c", "z"]);
    let row = [tag("a|<|c"), a.clone(), mark.clone(), b.clone()];
    let read = [tag("a"), mark.clone(), c, code("a | < | b")];
    assert_eq!(lost(&row, &read), [2]);
    let row = [z.clone(), a, tag("q|<"), mark.clone(), tag("a|<|b")];
    let read = [z, code("a | < | x"), tag("a"), mark, b];
    assert_eq!(lost(&row, &read), [3]);
}

#[test]
fn the_marks_beside_a_split_cell_stand() {
    let [a, mark, b, z] = cells(["a", "<", "b", "z"]);
    let [first, second] = [[&a, &mark], [&mark, &mark]].map(|cells| cells.map(Clone::clone));
    let row = [&first[..], &[tag("a|b")], &second, std::slice::from_ref(&z)].concat();
    let read = [
        &first[..],
        &[tag("a"), b.clone()],
        &second,
        std::slice::from_ref(&z),
    ]
    .concat();
    assert!(lost(&row, &read).is_empty());
    let last = [z, mark.clone(), b];
    let row = [&first[..], &[tag("a|<|<|b")], &last].concat();
    let read = [&first[..], &[tag("a"), mark], &last].concat();
    assert!(lost(&row, &read).is_empty());
}

#[test]
fn the_marks_of_a_joined_head_row_count() {
    let row = cells(["z", "<", "a", "<", "b", "<", "x"]);
    let [z, mark, x] = cells(["z", "<", "x"]);
    let read = [z, mark.clone(), code("a |= < |= b"), mark, x];
    assert_eq!(lost(&row, &read), [3]);
}

#[test]
fn a_cell_that_adds_a_mark_hides_none_that_another_one_loses() {
    let with = |name: &str, value: &str| {
        cell(&json!([{"type": "tag", "name": name}, {"type": "text", "value": value}]))
    };
    let [z, a, mark, b, less, name] = cells(["z", "a", "<", "b", "< b", "#a"]);
    for added in [" <", "\t<", "=<", "= <"] {
        let row = [
            z.clone(),
            with("a|<", " b"),
            a.clone(),
            mark.clone(),
            mark.clone(),
            b.clone(),
            with("a|", added),
        ];
        let joined = code("a | < | < | b");
        let read = [
            z.clone(),
            tag("a"),
            less.clone(),
            joined,
            name.clone(),
            mark.clone(),
        ];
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
    let [z, mark, last, name] = cells(["z", "<", " <", "#<"]);
    let row = [tag("<"), z.clone(), mark.clone(), last.clone()];
    assert!(lost(&row, &[name, z, mark, last]).is_empty());
    let row = cells(["a", "<", "b", "<", "c"]);
    let [a, mark, c] = cells(["a", "<", "c"]);
    assert_eq!(
        lost(&row, &[a.clone(), mark.clone(), code("b | < | c")]),
        [3]
    );
    assert_eq!(lost(&row, &[code("a | < | b"), mark, c]), [1]);
}
