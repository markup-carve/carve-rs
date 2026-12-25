//! C2-A-175, C2-W-125: the link or span around a ruby reads back where its bracket repair reads through the
//! ruby (carve#7176). Trees and outputs are those of the carve-js tests at e0a38dfb.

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
    // sp(r([[t("c")],[t("x]")]], [[t("a[b")],[]]))
    (
        r#"[{"type":"span","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"c"}],"annotation":[{"type":"text","value":"x]"}]},{"type":"ruby_pair","base":[{"type":"text","value":"a[b"}],"annotation":[]}]}]}]"#,
        "[c(x\\])a\\[b()]{}\n",
        &["/children/0/children/0/children/0"],
    ),
    // sp(r([[sp(t("x]"))],[t("y")]]))
    (
        r#"[{"type":"span","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"span","children":[{"type":"text","value":"x]"}]}],"annotation":[{"type":"text","value":"y"}]}]}]}]"#,
        "[[x\\]]{}(y)]{}\n",
        &["/children/0/children/0/children/0"],
    ),
    // sp(r([[t("p[")],[t("x")]]), t("a[b"))
    (
        r#"[{"type":"span","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"p["}],"annotation":[{"type":"text","value":"x"}]}]},{"type":"text","value":"a[b"}]}]"#,
        "[p\\[(x)a\\[b]{}\n",
        &["/children/0/children/0/children/0"],
    ),
    // sp(r([[t("a[b")],[t("a[b]c")]]))
    (
        r#"[{"type":"span","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a[b"}],"annotation":[{"type":"text","value":"a[b]c"}]}]}]}]"#,
        "[a\\[b(a[b]c)]{}\n",
        &["/children/0/children/0/children/0"],
    ),
    // sp(r([[t("q]r")],[t("*a*")]]), t("p["))
    (
        r#"[{"type":"span","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"q]r"}],"annotation":[{"type":"text","value":"*a*"}]}]},{"type":"text","value":"p["}]}]"#,
        "[q\\]r(\\*a*)p\\[]{}\n",
        &["/children/0/children/0/children/0"],
    ),
    // sp(r([[ln(t("[y"))],[t("x]")]]), t("a\\]"))
    (
        r#"[{"type":"span","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"link","href":"/u","children":[{"type":"text","value":"[y"}]}],"annotation":[{"type":"text","value":"x]"}]}]},{"type":"text","value":"a\\]"}]}]"#,
        "[[\\[y](/u)(x\\])a\\\\\\]]{}\n",
        &["/children/0/children/0/children/0"],
    ),
    // sp(t("x]"), r([[t("*a*")],[t("[")]]))
    (
        r#"[{"type":"span","children":[{"type":"text","value":"x]"},{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"*a*"}],"annotation":[{"type":"text","value":"["}]}]}]}]"#,
        "[x\\]\\*a*(\\[)]{}\n",
        &["/children/0/children/0/children/1"],
    ),
    // sp(t("x]"), r([[r([[t("q]r")],[t("[")]])],[]], [[t("[y")],[t("[y")]]))
    (
        r#"[{"type":"span","children":[{"type":"text","value":"x]"},{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"q]r"}],"annotation":[{"type":"text","value":"["}]}]}],"annotation":[]},{"type":"ruby_pair","base":[{"type":"text","value":"[y"}],"annotation":[{"type":"text","value":"[y"}]}]}]}]"#,
        "[x\\]q\\]r(\\[)()\\[y(\\[y)]{}\n",
        &[
            "/children/0/children/0/children/1",
            "/children/0/children/0/children/1/pairs/0/base/0",
        ],
    ),
    // ln(r([[t("c")],[t("x]")]], [[t("a[b")],[]]))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"c"}],"annotation":[{"type":"text","value":"x]"}]},{"type":"ruby_pair","base":[{"type":"text","value":"a[b"}],"annotation":[]}]}]}]"#,
        "[c(x\\])a\\[b()](/u)\n",
        &["/children/0/children/0/children/0"],
    ),
    // ln(r([[t("a")],[t("p[")]], [[t("x]")],[]]))
    (
        r#"[{"type":"link","href":"/u","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a"}],"annotation":[{"type":"text","value":"p["}]},{"type":"ruby_pair","base":[{"type":"text","value":"x]"}],"annotation":[]}]}]}]"#,
        "[a(p\\[)x\\]()](/u)\n",
        &["/children/0/children/0/children/0"],
    ),
    // r([[sp(t("x]"))],[t("y")]])
    (
        r#"[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"span","children":[{"type":"text","value":"x]"}]}],"annotation":[{"type":"text","value":"y"}]}]}]"#,
        "[x\\]]{}(y)\n",
        &["/children/0/children/0"],
    ),
    // sp(sc(t("x]")), sc(t("a[b")))
    (
        r#"[{"type":"span","children":[{"type":"small_caps","children":[{"type":"text","value":"x]"}]},{"type":"small_caps","children":[{"type":"text","value":"a[b"}]}]}]"#,
        "[x\\]a\\[b]{}\n",
        &[
            "/children/0/children/0/children/0",
            "/children/0/children/0/children/1",
        ],
    ),
    // sp(r([[t("`c`")],[t("x]")]]))
    (
        r#"[{"type":"span","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"`c`"}],"annotation":[{"type":"text","value":"x]"}]}]}]}]"#,
        "[\\`c`(x\\])]{}\n",
        &["/children/0/children/0/children/0"],
    ),
    // r([[sp(t("*a*"))],[t("x")]])
    (
        r#"[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"span","children":[{"type":"text","value":"*a*"}]}],"annotation":[{"type":"text","value":"x"}]}]}]"#,
        "[\\*a*]{}(x)\n",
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

#[test]
fn group_with_a_ruby_writes_as_the_group_with_its_text() {
    let em = r#"{"type":"emphasis","children":[{"type":"text","value":"a[b"}]}"#;
    let with_ruby = format!(
        r#"[{{"type":"link","href":"/u","children":[{{"type":"text","value":"x"}},{{"type":"ruby","pairs":[{{"type":"ruby_pair","base":[{em}],"annotation":[{{"type":"text","value":"]"}}]}}]}},{{"type":"text","value":"]"}}]}},{{"type":"text","value":"x]"}}]"#
    );
    let as_text = format!(
        r#"[{{"type":"link","href":"/u","children":[{{"type":"text","value":"x"}},{em},{{"type":"text","value":"(])"}},{{"type":"text","value":"]"}}]}},{{"type":"text","value":"x]"}}]"#
    );
    // Stage B reports the source-less ruby as lost; the equivalent literal
    // text reads back and therefore takes the earlier bracket repair.
    assert_eq!(
        write(&doc(&with_ruby)),
        (
            "[x/a\\[b/(])\\]](/u)x]\n".to_owned(),
            vec!["/children/0/children/0/children/1".to_owned()]
        )
    );
    assert_eq!(
        write(&doc(&as_text)),
        ("[x{/a[b/}(])\\]](/u)x]\n".to_owned(), vec![])
    );
}

#[test]
fn text_outside_a_ruby_keeps_its_escapes_after_an_earlier_write() {
    let outside = doc(
        r#"[{"type":"link","href":"/u","children":[{"type":"text","value":"`c`"},{"type":"text","value":"]"}]}]"#,
    );
    let alone = write(&outside).0;
    write(&doc(
        r#"[{"type":"span","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"`c`"}],"annotation":[{"type":"text","value":"x]"}]}]}]}]"#,
    ));
    assert_eq!(write(&outside).0, alone);
}
