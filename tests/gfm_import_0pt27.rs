//! 0.1 GFM import behavior carried into the 0.2 hub (carve#7056, carve#7043,
//! carve#7101, carve#7113, carve#7114, carve#7052).

use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn gfm(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{source:?}: {e}"))
        .source
}

fn html(carve: &str) -> String {
    api::render(carve, &Options::default()).unwrap()
}

/// 0.1 `src/markdown_import/tests.rs::a_typed_opener_is_frontmatter_whatever_its_content`.
#[test]
fn a_typed_frontmatter_opener_is_frontmatter() {
    for (source, expected) in [
        (
            "---toml\ntitle = \"Hi\"\n---\n\nBody.\n",
            "---toml\ntitle = \"Hi\"\n---\n\nBody.\n",
        ),
        (
            "--- toml\ntitle = \"Hi\"\n---\n\nBody.\n",
            "---toml\ntitle = \"Hi\"\n---\n\nBody.\n",
        ),
        (
            "---toml\n[table]\ntitle = \"Hi\"\n---\n\nBody.\n",
            "---toml\n[table]\ntitle = \"Hi\"\n---\n\nBody.\n",
        ),
        (
            "---json\n{\"a\": 1}\n---\n\nBody.\n",
            "---json\n{\"a\": 1}\n---\n\nBody.\n",
        ),
        (
            "---neon\n- one\n---\n\nBody.\n",
            "---neon\n- one\n---\n\nBody.\n",
        ),
        ("---toml\n---\n\nBody.\n", "---toml\n---\n\nBody.\n"),
        ("---yaml\nFoo\n---  \n\nBody.\n", "---\nFoo\n---\n\nBody.\n"),
    ] {
        let imported = gfm(source);
        assert_eq!(imported, expected, "{source:?}");
        assert_eq!(html(&imported), "<p>Body.</p>", "{source:?}");
    }
}

/// 0.1 `src/markdown_import/destination_encoding_tests.rs` and the carve-js 0.1.17
/// destination tests named on carve#7043: an authored destination keeps its
/// characters; only whitespace and control characters are encoded.
#[test]
fn authored_destinations_are_not_re_encoded() {
    for (source, expected) in [
        ("[x](<é/中?q=a&b=c>)", "[x](é/中?q=a&b=c)"),
        (
            "[a](/ü.png) and ![b](/ü.png) and [c](/%C3%BC)",
            "[a](/ü.png) and ![b](/ü.png) and [c](/%C3%BC)",
        ),
        ("[a](/ü[x].png?q=ö#über)", "[a](/ü[x].png?q=ö#über)"),
        ("[a](https://bücher.de/ö)", "[a](https://bücher.de/ö)"),
        (r"[x](/a[b]c%25\)d)", r"[x](/a[b]c%25\)d)"),
        ("[x](/x]y[z%)", "[x](/x]y[z%)"),
        ("[u]( \"t\")", "[u](\"t\")"),
        ("[x](http://u/[a])", "[x](http://u/[a])"),
        ("[x](http://u/BT|<>)", "[x](http://u/BT|<>)"),
        ("[x](<u-}>)", "[x](u-})"),
        (
            r"<https://x/\BTaBT>",
            r"[https://x/\\\BTa\BT](https://x/\BTaBT)",
        ),
        ("[x](a%zz)", "[x](a%zz)"),
        ("[x](<a b>)", "[x](a%20b)"),
        ("[x](<é b>)", "[x](é%20b)"),
        ("a ![x](<a b>)", "a ![x](a%20b)"),
        ("[x](<a'b>)", "[x](a'b)"),
    ] {
        let (source, expected) = (source.replace("BT", "`"), expected.replace("BT", "`"));
        assert_eq!(gfm(&source).trim_end(), expected, "{source:?}");
    }
}
