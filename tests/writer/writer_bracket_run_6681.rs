//! carve#6681: a reference label can change when its opener is escaped. Stage B
//! reports the final unspellable bracket run after its bounded fallback.

use crate::written_source::written_as;
use carve::api::{Carve, RenderOptions, Tree, WriteOptions, encode_tree};

fn semantic(tree: &Tree) -> serde_json::Value {
    fn strip(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                for key in ["pos", "srcByteLength", "stages"] {
                    fields.remove(key);
                }
                fields.values_mut().for_each(strip);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut value: serde_json::Value = serde_json::from_str(&encode_tree(tree)).unwrap();
    strip(&mut value);
    value
}

#[test]
fn bracket_runs_follow_reported_rounds() {
    let carve = Carve::new();
    let parse_options = RenderOptions::default();
    let write_options = WriteOptions::default();
    for (source, expected) in [
        ("\\[\\[\\[x\\]\n\n[x]: /u\n", "\\[[\\[x]\n\n[x]: /u\n"),
        (
            "\\[\\[\\[x\\]\\[\\]\n\n[x]: /u\n",
            "\\[[\\[x]\\[]\n\n[x]: /u\n",
        ),
        (
            "\\[\\[\\[a\\]\\[x\\]\n\n[x]: /u\n",
            "\\[[\\[a]\\[x]\n\n[x]: /u\n",
        ),
        ("\\[\\[x\\]\n\n[x]: /u\n", "\\[\\[x]\n\n[x]: /u\n"),
        ("\\[\\[x\\[a [b\\] c](u)\n", "\\[[x\\[a [b\\] c](u)\n"),
        ("\\[\\[a \\[a [b\\] c](/u)\n", "\\[[a \\[a [b\\] c](/u)\n"),
        ("\\[\\[\\[x \\[b\\] c\\](u)\n", "\\[[\\[x \\[b] c](u)\n"),
    ] {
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
        assert_eq!(semantic(&tree), semantic(&back), "{source:?}");
        assert_eq!(
            carve
                .format(expected, &carve::api::FormatOptions::default())
                .unwrap(),
            expected
        );
    }
    let source = "\\[\\[\\[x\\](u)\n";
    let tree = carve.parse(source, &parse_options.parse_options()).unwrap();
    let written = carve.write_with_diagnostics(&tree, &write_options).unwrap();
    // carve#7872 (ruling B): the plain fallback of C2-W-088 writes the run without loss.
    let expected = "\\[\\[\\[x](u)\n";
    assert_eq!(written_as(&written.source, expected), expected);
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
}
