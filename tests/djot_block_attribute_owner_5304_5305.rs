//! Djot block attributes and definition terms as djot.js 0.3.2 owns them
//! (carve-rs#5304, carve-rs#5305; readiness cases CC-2698 and CC-2711).
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, WriteOptions};

fn imported(source: &str) -> String {
    let carve = Carve::new();
    let tree = carve
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .tree;
    carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap()
        .output
}

fn check(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(imported(source), *expected, "{source:?}");
    }
}

#[test]
fn attributes_past_a_closer_survive_a_dropped_group_and_blank_lines() {
    check(&[
        (
            "::: box\n{.a}\n:::\n\n{% c %}\n\nnext\n",
            "::: box\n\n:::\n\n{.a}\nnext\n",
        ),
        (
            "::: box\n{.a}\n:::\n\n{.b}\n\nnext\n",
            "::: box\n\n:::\n\n{.a}\nnext\n",
        ),
        (
            "::: box\n{.a}\n:::\n\n\nnext\n",
            "::: box\n\n:::\n\n{.a}\nnext\n",
        ),
    ]);
}

#[test]
fn a_blank_line_drops_held_attributes_unless_it_closes_their_container() {
    check(&[
        ("{.a}\n\nnext\n", "next\n"),
        ("{.a}\n{% c %}\n\nnext\n", "next\n"),
        ("> {.a}\n\nnext\n", ">\n\n{.a}\nnext\n"),
        ("> {.a}\n\n\nnext\n", ">\n\nnext\n"),
        ("- {.a}\n\nnext\n", "- %%\n\nnext\n"),
    ]);
}

#[test]
fn the_first_paragraph_after_a_bare_definition_marker_is_the_term() {
    check(&[
        (":\n\n  x\n\n  y\n", ":: x\n: y\n"),
        (":\n\n\n  x\n\n  y\n", ":: x\n: y\n"),
        (":\n\n  {.c}\n  x\n\n  y\n", ":: x\n: y\n"),
        (":\n\n  x\n", ":: x\n: %%\n"),
        (":\n\n  - a\n\n  y\n", ":: %%\n: - a\n\n  y\n"),
        (":\n\n  # h\n\n  y\n", ":: %%\n: = h\n\n  y\n"),
    ]);
}

#[test]
fn attributes_before_a_definition_item_do_not_reach_its_term() {
    check(&[
        (":\n  - l\n  {.a}\n: t\n", ":: %%\n: - l\n:: t\n: %%\n"),
        (
            ":\n  | c |\n\n  {.a}\n: t\n",
            ":: %%\n: | c |\n:: t\n: %%\n",
        ),
        (
            ": x\n\n  | c |\n  {.a}\n: t\n",
            ":: x\n: | c |\n:: t\n: %%\n",
        ),
    ]);
}
