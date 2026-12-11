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
    ("_foo@bar.com._", "[_foo@bar.com](mailto:_foo@bar.com)._\n"),
    ("_foo@bar.com_", "/[foo@bar.com](mailto:foo@bar.com)/\n"),
    ("_a@b.com\\-z_", "[_a@b.com](mailto:_a@b.com)-z_\n"),
    ("_a@b.com\\__", "[_a@b.com](mailto:_a@b.com)__\n"),
    ("[a@b.c\\-", "[a@b.c-\n"),
    ("[a@b.com\\_", "[a@b.com_\n"),
    (
        "_mailto:a@b.com\\__",
        "/mailto:[a@b.com](mailto:a@b.com)_/\n",
    ),
    ("é a\\-b@c.d", "é [a-b@c.d](mailto:a-b@c.d)\n"),
    ("[a `b` www. x", "[a `b` www. x\n"),
    ("[a *b* www.foo", "[a /b/ www.foo\n"),
    ("`[` www.foo", "`[` [www.foo](http://www.foo)\n"),
    (
        "<span title=\"[\">www.foo",
        "`<span title=\"[\">`{=html}www.foo\n",
    ),
    (
        "<span title=\"[\"> www.foo",
        "`<span title=\"[\">`{=html} [www.foo](http://www.foo)\n",
    ),
    (
        "[_foo@bar.com._](https://example.com)",
        "[/foo@bar.com./](https://example.com)\n",
    ),
    ("www. x", "[www](http://www). x\n"),
    ("www. ", "[www](http://www).\n"),
    ("www.\t", "[www](http://www).\n"),
    ("# www. ", "= www.\n"),
    ("# www.\t", "= www.\n"),
    ("| www. |\n|---|", "|= www. |\n"),
    ("\\[www. x", "[[www](http://www). x\n"),
    ("www._\\_", "www.__\n"),
    ("www._\\-z", "www._-z\n"),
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
    ("[xmpp:a@b.c](xmpp:a@b.c)", "[xmpp:a@b.c](xmpp:a@b.c)\n"),
    ("<xmpp:a@b.c>", "<xmpp:a@b.c>\n"),
    ("`c`\\+xBcx\\@ex-a.org.", "`c`+xBcx@ex-a.org.\n"),
    ("_a_\\-\\@x.com", "/a/-\\@x.com\n"),
    (
        "*see a9@ex-a.org\\_*",
        "/see [a9@ex-a.org](mailto:a9@ex-a.org)_/\n",
    ),
    (
        "xmpp:9\\+99@q.r.st)",
        "xmpp:[9+99@q.r.st](mailto:9+99@q.r.st))\n",
    ),
    (
        "&#x61;Bc9@ex-a.org*",
        "a[Bc9@ex-a.org](mailto:Bc9@ex-a.org)*\n",
    ),
    ("&amp;b@c.d", "&[b@c.d](mailto:b@c.d)\n"),
    (
        "| mailto:_Bc.\\@c.d&amp; |\n|---|\n",
        "|= [mailto:_Bc.\\@c.d](mailto:_Bc.@c.d)& |\n",
    ),
    ("~~&#x61;\\-a@c.d`c`~~", "{-a[-a@c.d](mailto:-a@c.d)`c`-}\n"),
    (
        "x\n_mailto:a\\@x.com_",
        "x\n/mailto:[a@x.com](mailto:a@x.com)/\n",
    ),
    ("**_mailto:+@c.d_**", "*/mailto:[+\\@c.d](mailto:+@c.d)/*\n"),
    ("**9x\\@ex-a.org\\_**", "*9x@ex-a.org_*\n"),
    ("\\_aBc@c.d\\_ x", "\\_aBc@c.d_ x\n"),
    ("x \\+.@x.com*", "x [+.\\@x.com](mailto:+.@x.com)*\n"),
    ("a www._ x", "a [www](http://www)._ x\n"),
    ("*www.*", "/[www](http://www)./\n"),
    ("[ www._ x", "[ www._ x\n"),
    ("x www.] x", "x [www](http://www).] x\n"),
    ("[ www.a x", "[ www.a x\n"),
    ("[a] www._", "[a] [www](http://www)._\n"),
];

/// carve-js reads `www.\@x.com` as a www literal; the email pass leaves the
/// address to it.
#[test]
fn an_escaped_address_after_www_is_no_email() {
    for source in ["www.\\@x.com", "a WWW.\\@x.com", "(www.\\_a@x.com"] {
        assert!(!import(source).contains("mailto:"), "{source:?}");
    }
}

#[test]
fn text_runs_link_as_cmark_gfm_reads_them() {
    for (source, expected) in CASES {
        assert_eq!(import(source), *expected, "{source:?}");
    }
}

#[test]
fn uncalled_note_assesses_the_recovered_email_link() {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": "[^a]: [x a@b.c\n"}).to_string(),
    ))
    .unwrap();
    assert!(
        response["ok"]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(
                |diagnostic| diagnostic["code"] == "markdown-literal-autolink"
                    && diagnostic["sourceLine"] == 1
            )
    );
}
