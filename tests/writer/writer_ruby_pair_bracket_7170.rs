//! C2-A-175, C2-W-125: ruby pair text keeps the bracket escapes of the link or span label it stands in
//! (carve#7170). Trees and outputs are those of the carve-js tests at e1b01cec.

use carve::api::{self, Carve, WriteOptions};
use serde_json::{Value, json};

fn doc(inlines: &str) -> Value {
    let children: Value = serde_json::from_str(inlines).unwrap();
    json!({"type": "document", "astVersion": "3.0", "children": [{"type": "paragraph", "children": children}]})
}

fn write(tree: &Value) -> (String, Vec<String>) {
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    let w = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let paths = w
        .diagnostics
        .iter()
        .map(|e| e.path.clone().unwrap_or_default())
        .collect();
    (w.source, paths)
}

const CASES: &[(&str, &str, &[&str])] = &[
    // ln(r([[t("a]b")],[t("x")]]))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a]b"}],"annotation":[{"type":"text","value":"x"}]}]}]}]"#,
        "[a\\]b(x)](/u)\n",
        &["/children/0/children/0/children/0"],
    ),
    // ln(r([[t("a")],[t("x]y")]]))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a"}],"annotation":[{"type":"text","value":"x]y"}]}]}]}]"#,
        "[a(x\\]y)](/u)\n",
        &["/children/0/children/0/children/0"],
    ),
    // ln(r([[t("a[b")],[t("x")]]))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a[b"}],"annotation":[{"type":"text","value":"x"}]}]}]}]"#,
        "[a\\[b(x)](/u)\n",
        &["/children/0/children/0/children/0"],
    ),
    // ln(r([[t("a")],[t("x[")]]))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a"}],"annotation":[{"type":"text","value":"x["}]}]}]}]"#,
        "[a(x\\[)](/u)\n",
        &["/children/0/children/0/children/0"],
    ),
    // ln(r([[t("a[b")],[t("x]")]]))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a[b"}],"annotation":[{"type":"text","value":"x]"}]}]}]}]"#,
        "[a[b(x])](/u)\n",
        &["/children/0/children/0/children/0"],
    ),
    // ln(r([[t("a[")],[t("x")]], [[t("b")],[t("]y")]]))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a["}],"annotation":[{"type":"text","value":"x"}]},{"type":"ruby_pair","base":[{"type":"text","value":"b"}],"annotation":[{"type":"text","value":"]y"}]}]}]}]"#,
        "[a[(x)b(]y)](/u)\n",
        &["/children/0/children/0/children/0"],
    ),
    // ln(t("p["), r([[t("a]b")],[t("x")]]))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"text","value":"p["},{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a]b"}],"annotation":[{"type":"text","value":"x"}]}]}]}]"#,
        "[p[a]b(x)](/u)\n",
        &["/children/0/children/0/children/1"],
    ),
    // ln(em(r([[t("a]b")],[t("x")]])))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"emphasis","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a]b"}],"annotation":[{"type":"text","value":"x"}]}]}]}]}]"#,
        "[/a\\]b(x)/](/u)\n",
        &["/children/0/children/0/children/0/children/0"],
    ),
    // ln(r([[st(t("a]b"))],[t("x")]]))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"strong","children":[{"type":"text","value":"a]b"}]}],"annotation":[{"type":"text","value":"x"}]}]}]}]"#,
        "[*a\\]b*(x)](/u)\n",
        &["/children/0/children/0/children/0"],
    ),
    // sp(r([[t("a]b")],[t("x")]]))
    (
        r#"[{"type":"span","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a]b"}],"annotation":[{"type":"text","value":"x"}]}]}]}]"#,
        "[a\\]b(x)]{}\n",
        &["/children/0/children/0/children/0"],
    ),
    // sp(r([[t("a[b")],[t("x")]]))
    (
        r#"[{"type":"span","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a[b"}],"annotation":[{"type":"text","value":"x"}]}]}]}]"#,
        "[a\\[b(x)]{}\n",
        &["/children/0/children/0/children/0"],
    ),
    // r([[t("a]b")],[t("x")]])
    (
        r#"[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a]b"}],"annotation":[{"type":"text","value":"x"}]}]}]"#,
        "a]b(x)\n",
        &["/children/0/children/0"],
    ),
];

#[test]
fn ruby_pair_text_writes_as_carve_js() {
    for (inlines, source, paths) in CASES {
        let (written, reported) = write(&doc(inlines));
        assert_eq!(&written, source, "{inlines}");
        assert_eq!(&reported, paths, "{inlines}");
    }
}
