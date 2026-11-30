//! Dollar math pairs as the carve-js construct pairs it (carve#7155 port):
//! a code span or a link that opens first hides its dollars, a formula that
//! opens first hides the backticks and brackets of its body, and a `$$$` run
//! opens at its last two dollars. Expected sources are carve-js main, GFM
//! then Markdown; they differ only in how an autolink is written.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(input: &str, format: ImportFormat) -> String {
    Carve::new()
        .import_from(
            input,
            format,
            &ImportOptions {
                math: true,
                ..ImportOptions::default()
            },
            &LossOptions::default(),
        )
        .expect("import")
        .source
}

#[test]
fn dollars_pair_in_the_carve_js_construct_order() {
    let cases = [
        (
            "a $x `y$ z` w$ v\n",
            "a $``x `y$ z` w`` v\n",
            "a $``x `y$ z` w`` v\n",
        ),
        ("$a `$` b$\n", "$``a `$` b``\n", "$``a `$` b``\n"),
        ("$$a `$$` b$$\n", "$$``a `$$` b``\n", "$$``a `$$` b``\n"),
        ("$$x$ y$$\n", "\\$$`x` y\\$$\n", "\\$$`x` y\\$$\n"),
        (
            "[15x$$1](u$v)`](u$v) a\n",
            "[15x\\$$`1](u`v)`](u$v) a\n",
            "[15x\\$$`1](u`v)`](u$v) a\n",
        ),
        ("# $a `$` b$\n", "= $``a `$` b``\n", "= $``a `$` b``\n"),
        (
            "> a $x `y$\n> z` w$ v\n",
            "> a $``x `y$\n> z` w`` v\n",
            "> a $``x `y$\n> z` w`` v\n",
        ),
        ("- $$$\n  a\n  $$\n", "- $$$`a`\n", "- $$$`a`\n"),
        ("x `$a`$ b$\n", "x `$a`$ b$\n", "x `$a`$ b$\n"),
        (
            "$a$ `b` $c `$` d$\n",
            "$`a` `b` $``c `$` d``\n",
            "$`a` `b` $``c `$` d``\n",
        ),
        ("[a $b](c$) d$\n", "[a $`b](c`) d$\n", "[a $`b](c`) d$\n"),
        (
            "<http://a$b> $c$\n",
            "<http://a$b> $`c`\n",
            "[http://a$b](http://a$b) $`c`\n",
        ),
        (
            "Title $x `y$\n===\n",
            "= Title $``x `y``\n",
            "= Title $``x `y``\n",
        ),
        (
            "`` `a` $x `$` y$\n",
            "\\`\\` `a` $``x `$` y``\n",
            "\\`\\` `a` $``x `$` y``\n",
        ),
        ("$$x$$\n", "$$`x`\n", "$$`x`\n"),
        ("$$x\ny$$\n", "$$`x\ny`\n", "$$`x\ny`\n"),
        ("> $$\n> a\n> $$ b\n", "> $$`a` b\n", "> $$`a` b\n"),
        (
            "$a `$` b$\n[b](c$d) e$\n",
            "$``a `$` b``\n[b](c$d) e$\n",
            "$``a `$` b``\n[b](c$d) e$\n",
        ),
        (
            "$$x$$\n[b](c$d) e$\n",
            "$$`x`\n[b](c$d) e$\n",
            "$$`x`\n[b](c$d) e$\n",
        ),
        (
            "# - $a `$` b$ [b](c$d) e$\n",
            "= - $``a `$` b`` [b](c$d) e$\n",
            "= - $``a `$` b`` [b](c$d) e$\n",
        ),
    ];
    for (input, gfm, markdown) in cases {
        assert_eq!(import(input, ImportFormat::Gfm), gfm, "{input:?}");
        assert_eq!(import(input, ImportFormat::Markdown), markdown, "{input:?}");
    }
}
