//! markup-carve/carve#8728, C2-I-104: a quote behind `:` or `=` closes when nothing it could open follows it.
use carve::api::{self, TreeTypographyOptions};
use serde_json::{Value, json};

const QUOTES: &[(&str, &str)] = &[
    ("\"Note:\" before", "“Note:” before"),
    ("\"Note:\", he said", "“Note:”, he said"),
    ("(\"Tip:\")", "(“Tip:”)"),
    ("key:\"value\" and a=\"b\"", "key:“value” and a=“b”"),
    ("key:\"*value*\"", "key:“<strong>value</strong>”"),
    ("key:\"`code`\"", "key:“<code>code</code>”"),
    ("'He said \"Note:\"'", "‘He said “Note:“‘"),
    (
        "Write \"Note:\" before it, or 'Tip:' instead.",
        "Write “Note:” before it, or ‘Tip:’ instead.",
    ),
    (
        "*\"a:\"* [\"b=\"](/u) \"c:\"{%n%} \"d=\"\\ e:\"[f](/v)\" \"g:\"\\\n\"h=\"",
        "<strong>“a:”</strong> <a href=\"/u\">“b=”</a> “c:” “d=”&nbsp;e:“<a href=\"/v\">f</a>” “g:”<br>\n“h=”",
    ),
    ("a:\"\\, b:\"\\* c:\"... d:\"--", "a:”, b:“* c:”… d:“–"),
    ("a:\"\nb=\"{%n%}, c:\"{%n%}{%m%}d", "a:”\nb=“, c:“d"),
    ("\"c:\" %% x\nd='e=' %% y", "“c:”\nd=‘e=’"),
    ("j:'90s k:'t l:'", "j:’90s k:‘t l:’"),
    // carve#8989: behind `=` the value may start with punctuation.
    (
        "path=\"./data\", ext=\".crv\" and sep=\",\".",
        "path=“./data”, ext=“.crv” and sep=“,”.",
    ),
    (
        "a='.' b='!x' c='?' d=')' e=']' f=';' g=':h'",
        "a=‘.’ b=‘!x’ c=‘?’ d=‘)’ e=‘]’ f=‘;’ g=‘:h’",
    ),
    ("k:\".x\" k:'.x'", "k:”.x” k:’.x’"),
    (
        "\"a=\" b, *\"c=\"* \"d=\"",
        "“a=” b, <strong>“c=”</strong> “d=”",
    ),
    (
        "{+\"a:\"+} {=\"b:\"=} /\"c:\"/",
        "<ins>“a:”</ins> <mark>“b:”</mark> <em>“c:”</em>",
    ),
];

/// The tree with every quote node typed as text again and without positions.
fn typed(value: &Value) -> Value {
    match value {
        Value::Array(items) => items.iter().map(typed).collect(),
        Value::Object(node)
            if node.get("type") == Some(&json!("smart_punctuation"))
                && matches!(node["source"].as_str(), Some("\"" | "'")) =>
        {
            json!({"type": "text", "value": node["source"]})
        }
        Value::Object(node) => Value::Object(
            node.iter()
                .filter(|(key, _)| *key != "pos")
                .map(|(key, value)| (key.clone(), typed(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn read(source: &str) -> api::Tree {
    api::parse(source, &api::ParseOptions::default()).expect("parse")
}

#[test]
fn renders_writes_and_reads_a_tree() {
    let html_of =
        |source: &str| api::render(source, &api::RenderOptions::default()).expect("render");
    for (source, content) in QUOTES {
        let html = format!("<p>{content}</p>");
        assert_eq!(html_of(source).trim_end(), html, "{source}");

        let tree = read(source);
        let written = api::Carve::default()
            .write(&tree, &api::WriteOptions::default())
            .expect("write");
        assert_eq!(
            html_of(&written).trim_end(),
            html,
            "{source} written as {written}"
        );

        let parsed: Value = serde_json::from_str(&api::encode_tree(&tree)).expect("json");
        let raw = api::decode_tree(
            &typed(&parsed).to_string(),
            &api::TreeReadOptions::default(),
        )
        .expect("valid tree");
        let out =
            api::smart_typography_tree(&raw, TreeTypographyOptions::default()).expect("transform");
        assert_eq!(
            api::render_tree(&out, &api::RenderOptions::default())
                .expect("render")
                .trim_end(),
            html,
            "{source} from a tree"
        );
    }
}
