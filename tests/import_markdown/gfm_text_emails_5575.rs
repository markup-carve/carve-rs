//! carve-rs#5575: cmark-gfm links an email in a text run over escapes and an
//! unbalanced `[`, keeps a `mailto:` only where no address character opens
//! it, and links `www.` alone as a host. Expected values are carve-js 761ec800.

use carve::api::json::call;
use serde_json::{Value, json};

fn import(source: &str) -> String {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": source}).to_string(),
    ))
    .unwrap();
    response["ok"]["source"].as_str().unwrap().to_string()
}

const CASES: &[(&str, &str)] = &[
    ("www.@", "[www.@](http://www.@)\n"),
    ("www. x", "[www](http://www). x\n"),
    ("a www.", "a www.\n"),
    ("\\_bar@x.com\n", "[_bar@x.com](mailto:_bar@x.com)\n"),
    ("a\\-b@c.d", "[a-b@c.d](mailto:a-b@c.d)\n"),
    ("a@b\\.com", "[a@b.com](mailto:a@b.com)\n"),
    ("foo\\@bar.com", "[foo@bar.com](mailto:foo@bar.com)\n"),
    (
        "[user@example.com\n",
        "[[user@example.com](mailto:user@example.com)\n",
    ),
    (
        "[a](b) [a_b@x.com\n",
        "[a](b) [[a_b@x.com](mailto:a_b@x.com)\n",
    ),
    ("_mailto:a@b.c", "_mailto:[a@b.c](mailto:a@b.c)\n"),
    ("_mailto:a\\+b@c.d", "_mailto:[a+b@c.d](mailto:a+b@c.d)\n"),
    ("xmpp:a@b.c", "xmpp:[a@b.c](mailto:a@b.c)\n"),
    ("mailto:a\\.b@c.d", "[mailto:a.b@c.d](mailto:a.b@c.d)\n"),
    (
        "x\\* mailto:a\\.b@c.d",
        "x* [mailto:a.b@c.d](mailto:a.b@c.d)\n",
    ),
    ("*x*\\_a@b.c", "/x/[_a@b.c](mailto:_a@b.c)\n"),
    ("a\\\\b@c.d", "a\\\\[b@c.d](mailto:b@c.d)\n"),
    ("<a@b.c>", "<a@b.c>\n"),
];

#[test]
fn text_runs_link_as_cmark_gfm_reads_them() {
    for (source, expected) in CASES {
        assert_eq!(import(source), *expected, "{source:?}");
    }
}
