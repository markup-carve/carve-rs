use crate::written_source::written_as;
use carve::api::{self, Carve, WriteOptions};

/// Supplied trees whose texts hold backtick runs: (tree, written source). Each reads back without a loss.
const CASES: &[(&str, &str)] = &[
    (
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"emphasis","children":[{"type":"text","value":"`"}]},{"type":"link","href":"","children":[{"type":"text","value":"`a"}]},{"type":"span","children":[{"type":"text","value":"a ``b` c"}],"attrs":{"classes":["c"]}}]}]}"#,
        r"/\`/[\`a]()[a \`\`b\` c]{.c}",
    ),
    (
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"emphasis","children":[{"type":"text","value":"``"}]},{"type":"text","value":"`a"},{"type":"emphasis","children":[{"type":"text","value":"``a`"}]}]}]}"#,
        r"/\`\`/\`a{/\`\`a\`/}",
    ),
    (
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"emphasis","children":[{"type":"text","value":"```a"}]},{"type":"inline_footnote","children":[{"type":"text","value":"`a"}]},{"type":"text","value":"a`"}]}]}"#,
        r"/\```a/^[\`a]a\`",
    ),
    (
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"emphasis","children":[{"type":"text","value":"```a"}]},{"type":"inline_footnote","children":[{"type":"text","value":"a`b"}]},{"type":"text","value":"``a`"}]}]}"#,
        r"/\`\`\`a/^[a\`b]\`\`a\`",
    ),
    (
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"link","href":"","children":[{"type":"text","value":"a``"}]},{"type":"span","children":[{"type":"text","value":"``a"}],"attrs":{"classes":["c"]}},{"type":"emphasis","children":[{"type":"text","value":"a``"}]},{"type":"link","href":"","children":[{"type":"text","value":"a``"}]}]}]}"#,
        r"[a\``]()[\``a]{.c}/a\``/[a\``]()",
    ),
    (
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"span","children":[{"type":"text","value":"a``"}],"attrs":{"classes":["c"]}},{"type":"inline_footnote","children":[{"type":"text","value":"```a"}]},{"type":"link","href":"","children":[{"type":"text","value":"a``"}]}]}]}"#,
        r"[a\`\`]{.c}^[\`\``a][a\``]()",
    ),
    (
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"a```b"},{"type":"emphasis","children":[{"type":"text","value":"`"}]},{"type":"link","href":"","children":[{"type":"text","value":"a`b"}]}]}]}"#,
        r"a\```b{/\`/}[a\`b]()",
    ),
    (
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"inline_footnote","children":[{"type":"text","value":"a``b"}]},{"type":"inline_footnote","children":[{"type":"text","value":"``a`"}]},{"type":"text","value":"```a"}]}]}"#,
        r"^[a\`\`b]^[``a`]```a",
    ),
    (
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"emphasis","children":[{"type":"text","value":"``"}]},{"type":"inline_footnote","children":[{"type":"text","value":"`a``"}]}]}]}"#,
        r"/\`\`/^[`a``]",
    ),
    (
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"link","href":"","children":[{"type":"text","value":"`a```"}]},{"type":"text","value":"`a``"}]}]}"#,
        r"[\`a\`\`\`]()\`a\``",
    ),
];

#[test]
fn backtick_runs_take_the_c2_w_088_candidates() {
    for (json, expected) in CASES {
        let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
        let written = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("written");
        let expected = format!("{expected}\n");
        assert_eq!(written_as(&written.source, &expected), expected, "{json}");
        assert!(
            written.diagnostics.is_empty(),
            "{json}: {:?}",
            written.diagnostics
        );
    }
}
