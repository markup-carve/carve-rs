use carve::api::{Carve, FormatOptions, ParseOptions, WriteOptions};

// carve-rs#5558: C2-W-088 reports an unheld construct in every leaf block, so a heading, term or cell escapes only
// the reported backtick kind, as a paragraph does, and keeps `_` and `*` bare.
#[test]
fn leaf_blocks_escape_only_the_reported_kind() {
    let carve = Carve::new();
    let shapes = [
        ("_[\\`a]()_ a`", "_[\\`a]()_ a\\`"),
        ("[a\\`](u)\\*\\*` a", "[a\\`](u)**\\` a"),
    ];
    let containers = [
        "{}\n",
        "= {}\n",
        "== {}\n",
        "> = {}\n",
        "- = {}\n",
        ":: {}\n: d\n",
        "| {} | x |\n",
        "|= {} |= x |\n| y | z |\n",
        "| a |\n^ {}\n",
        "::: |\n{}\n:::\n",
    ];
    for container in containers {
        for (bare, ruled) in shapes {
            let source = container.replace("{}", bare);
            let expected = container.replace("{}", ruled);
            let formatted = carve.format(&source, &FormatOptions::default()).unwrap();
            assert_eq!(formatted, expected, "fmt {source:?}");
            assert_eq!(
                carve.format(&expected, &FormatOptions::default()).unwrap(),
                expected,
                "stable {expected:?}"
            );
            let tree = carve.parse(&source, &ParseOptions::default()).unwrap();
            assert_eq!(
                carve.write(&tree, &WriteOptions::default()).unwrap(),
                expected,
                "write {source:?}"
            );
        }
    }
}
