//! C2-W-088: a later closer repair does not cancel a bracket kind reported by the bare round.

use carve::api::{Carve, RenderOptions, Tree, WriteOptions, encode_tree};

fn semantic_tree(tree: &Tree) -> serde_json::Value {
    fn strip(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                for key in ["pos", "srcByteLength", "stages"] {
                    fields.remove(key);
                }
                for child in fields.values_mut() {
                    strip(child);
                }
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut value = serde_json::from_str(&encode_tree(tree)).unwrap();
    strip(&mut value);
    value
}

fn check(source: &str, expected: &str) {
    let carve = Carve::new();
    let parse_options = RenderOptions::default();
    let write_options = WriteOptions::default();
    let tree = carve.parse(source, &parse_options.parse_options()).unwrap();
    let written = carve.write_with_diagnostics(&tree, &write_options).unwrap();
    assert!(
        written.diagnostics.is_empty(),
        "{source:?}: {:?}",
        written.diagnostics
    );
    assert_eq!(written.source, expected, "{source:?}");
    let back = carve
        .parse(expected, &parse_options.parse_options())
        .unwrap();
    assert_eq!(semantic_tree(&tree), semantic_tree(&back), "{source:?}");
    assert_eq!(
        carve
            .format(expected, &carve::api::FormatOptions::default())
            .unwrap(),
        expected
    );
}

#[test]
fn bracket_before_caret_4899() {
    check(
        "- b/^[[][]\\`[`\\]x][^]\n",
        "- b/^\\[[]\\[]\\`\\[\\`]x]\\[^]\n",
    );
    check(
        "*\\^[/a`/][^]\\]\n\n[^]: /u\n",
        "*^\\[/a`/]\\[^]]\n\n[^]: /u\n",
    );
    check("/[`<^[^\\[][^]^[[a][a]\n", "/[`<^[^\\[][^]^[[a][a]\n");
}

#[test]
fn kind_survives_later_link_or_span_closer_4801() {
    check(
        "[x a\\]b](u) [y [c\\]d]())\n",
        "[x a\\]b](u) \\[y [c\\]d]())\n",
    );
    check("[[c\\]d]{.k}\n", "\\[[c\\]d]{.k}\n");
    check("[x](u) [[c\\]d]{.k})\n", "[x](u) \\[[c\\]d]{.k})\n");
}

#[test]
fn bracket_before_span_closer_4793() {
    check("[a [b\\] c]{.z}\n", "\\[a [b\\] c]{.z}\n");
    check("x[\\]](u)[a[\\]](u)\n", "x[\\]](u)\\[a[\\]](u)\n");
}
