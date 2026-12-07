//! carve-js main parity for GFM abbreviation expansions (carve#7123) and
//! multiline or nested definitions (carve#7065). Expected values are the
//! carve-js 7c4528ff outputs, from its port-abbreviation tests.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

const CASES: &[(&str, &str)] = &[
    ("*[A]: `foo\nbar`\n\nA\n", "*[A]: `foo bar`\n\nA\n"),
    ("*[A]: ``foo\nbar``\n\nA\n", "*[A]: `foo bar`\n\nA\n"),
    (
        "*[A]: before `foo\nbar` after\n\nA\n",
        "*[A]: before `foo bar` after\n\nA\n",
    ),
    (
        "*[A]: [link](/url) `foo\nbar`\n\nA\n",
        "*[A]: [link](/url) `foo bar`\n\nA\n",
    ),
    (
        "*[A]: `foo\nbar` ~~strike~~\n\nA\n",
        "*[A]: `foo bar` ~strike~\n\nA\n",
    ),
    ("*[A]: `&amp;\nfoo`\n\nA\n", "*[A]: `&amp; foo`\n\nA\n"),
    ("*[A]: `&#38;\nfoo`\n\nA\n", "*[A]: `&#38; foo`\n\nA\n"),
    ("*[A]: ` foo\nbar `\n\nA\n", "*[A]: `foo bar`\n\nA\n"),
    ("*[A]: `  foo\nbar  `\n\nA\n", "*[A]: ` foo bar `\n\nA\n"),
    (
        "*[A]: `   foo\nbar   `\n\nA\n",
        "*[A]: `  foo bar  `\n\nA\n",
    ),
    ("*[A]: ``  foo\nbar  ``\n\nA\n", "*[A]: ` foo bar `\n\nA\n"),
    ("*[A]: `  foo\nbar `\n\nA\n", "*[A]: ` foo bar`\n\nA\n"),
    ("*[A]: ` foo\nbar  `\n\nA\n", "*[A]: `foo bar `\n\nA\n"),
    (
        "*[A]: `x` <code><br></code><br>y\n\nA\n",
        "*[A]: `x` `<code>`{=html}`<br>`{=html}`</code>`{=html}`<br>`{=html}y\n\nA\n",
    ),
    (
        "*[A]: <code><br></code> `x`\n\nA\n",
        "*[A]: `<code>`{=html}`<br>`{=html}`</code>`{=html} `x`\n\nA\n",
    ),
    (
        "*[A]: `<code>` <code><br></code>\n\nA\n",
        "*[A]: `<code>` `<code>`{=html}`<br>`{=html}`</code>`{=html}\n\nA\n",
    ),
    (
        "*[A]: `x` <code>a<br>b</code>\n\nA\n",
        "*[A]: `x` `<code>`{=html}a`<br>`{=html}b`</code>`{=html}\n\nA\n",
    ),
    (
        "*[A]: `x` <pre><code>a<br>b</code></pre>\n\nA\n",
        "*[A]: `x` `<pre>`{=html}`<code>`{=html}a`<br>`{=html}b`</code>`{=html}`</pre>`{=html}\n\nA\n",
    ),
    (
        "*[A]: <script>x</script> *em*\n\nA\n",
        "*[A]: `<script>`{=html}x`</script>`{=html} /em/\n\nA\n",
    ),
    (
        "*[A]: <style>x</style> *em*\n\nA\n",
        "*[A]: `<style>`{=html}x`</style>`{=html} /em/\n\nA\n",
    ),
    (
        "*[A]: <textarea>x</textarea> *em*\n\nA\n",
        "*[A]: `<textarea>`{=html}x`</textarea>`{=html} /em/\n\nA\n",
    ),
    (
        "*[A]: <script>x</script> `code`\n\nA\n",
        "*[A]: `<script>`{=html}x`</script>`{=html} `code`\n\nA\n",
    ),
    (
        "*[A]: <script>x</script> <code><br></code> *em*\n\nA\n",
        "*[A]: `<script>`{=html}x`</script>`{=html} `<code>`{=html}`<br>`{=html}`</code>`{=html} /em/\n\nA\n",
    ),
    ("*[A]: ~~strike~~\n\nA\n", "*[A]: ~strike~\n\nA\n"),
    ("*[A]: *italic*\n\nA\n", "*[A]: /italic/\n\nA\n"),
    ("*[A]: ~~*both*~~\n\nA\n", "*[A]: ~/both/~\n\nA\n"),
    ("*[A]: *~~both~~*\n\nA\n", "*[A]: /~both~/\n\nA\n"),
    ("*[A]: <del>strike</del>\n\nA\n", "*[A]: ~strike~\n\nA\n"),
    ("*[A]: <s>strike</s>\n\nA\n", "*[A]: ~strike~\n\nA\n"),
    (
        "*[A]: <img alt=\"<del>\" src=\"/x\">\n\nA\n",
        "*[A]: `<img alt=\"<del>\" src=\"/x\">`{=html}\n\nA\n",
    ),
    ("*[A]: ~~word~~  \n\nA\n", "*[A]: ~word~  \n\nA\n"),
    (
        "*[A]: one<br>two\n\nA\n",
        "*[A]: one`<br>`{=html}two\n\nA\n",
    ),
    ("*[A]: ~~x~~<br>y\n\nA\n", "*[A]: ~x~`<br>`{=html}y\n\nA\n"),
    (
        "*[A]: a<br title=\"a`b\">c\n\nA\n",
        "*[A]: a``<br title=\"a`b\">``{=html}c\n\nA\n",
    ),
    (
        "*[A]: ~~x~~<code><br></code><br>y\n\nA\n",
        "*[A]: ~x~`<code>`{=html}`<br>`{=html}`</code>`{=html}`<br>`{=html}y\n\nA\n",
    ),
    ("*[A]: `<code>`\n\nA\n", "*[A]: `<code>`\n\nA\n"),
    ("*[A]: <code>x</code>\n\nA\n", "*[A]: `x`\n\nA\n"),
    (
        "*[A]: <code>x</code> and `y`\n\nA\n",
        "*[A]: `x` and `y`\n\nA\n",
    ),
    (
        "*[A]: <del class=\"x\">word</del>\n\nA\n",
        "*[A]: `<del class=\"x\">`{=html}word`</del>`{=html}\n\nA\n",
    ),
    (
        "*[A]: ~~x~~<span title=\"<br>\">y</span><br>z\n\nA\n",
        "*[A]: ~x~`<span title=\"<br>\">`{=html}y`</span>`{=html}`<br>`{=html}z\n\nA\n",
    ),
    (
        "*[A]: <del><del class=\"x\">x</del>y</del>\n\nA\n",
        "*[A]: ~`<del class=\"x\">`{=html}x~y`</del>`{=html}\n\nA\n",
    ),
    (
        "*[A]: <del><del>x</del>y</del>\n\nA\n",
        "*[A]: `<del>`{=html}~x~y`</del>`{=html}\n\nA\n",
    ),
    (
        "*[A]: <script><del>x</del></script>\n\nA\n",
        "*[A]: `<script>`{=html}~x~`</script>`{=html}\n\nA\n",
    ),
    (
        "*[A]: <script>const s=\"</code><del>x</del>\";</script>\n\nA\n",
        "*[A]: `<script>`{=html}const s=\\\"`</code>`{=html}~x~\\\";`</script>`{=html}\n\nA\n",
    ),
    ("*[A]: *alpha*\n\nA\n", "*[A]: /alpha/\n\nA\n"),
    ("*[A]: <b>alpha</b>\n\nA\n", "*[A]: *alpha*\n\nA\n"),
    ("*[A]: **alpha**\n\nA\n", "\\*[A]: *alpha*\n\nA\n"),
    (
        "*[A]: <a href=\"javascript:alert(1)\">alpha</a>\n\nA\n",
        "*[A]: `<a href=\"javascript:alert(1)\">`{=html}alpha`</a>`{=html}\n\nA\n",
    ),
    ("*[A]: alpha &amp; beta\n\nA\n", "*[A]: alpha & beta\n\nA\n"),
    ("*[A]: a\\*b\n\nA\n", "*[A]: a\\*b\n\nA\n"),
    (
        "*[A]: `&amp;` and &amp;\n\nA\n",
        "*[A]: `&amp;` and &\n\nA\n",
    ),
    ("> *[A]: alpha\n> A here.\n", "> A here.\n\n*[A]: alpha\n"),
    ("- *[A]: alpha\n  A here.\n", "- A here.\n\n*[A]: alpha\n"),
    (
        "> > *[A]: alpha\n> > A here.\n",
        "> > A here.\n\n*[A]: alpha\n",
    ),
    (
        "- > *[A]: alpha\n  > A here.\n",
        "- > A here.\n\n*[A]: alpha\n",
    ),
    (
        "*[A]: `foo\nbar`\n*[B]: beta\n\nA B\n",
        "*[A]: `foo bar`\n\n*[B]: beta\n\nA B\n",
    ),
    ("> *[A]: `foo\n> bar`\n> A\n", "> A\n\n*[A]: `foo bar`\n"),
    ("- *[A]: `foo\n  bar`\n  A\n", "- A\n\n*[A]: `foo bar`\n"),
    (
        "- > *[A]: `foo\n  > bar`\n  > A\n",
        "- > A\n\n*[A]: `foo bar`\n",
    ),
    ("\\*[A]: `foo\nbar`\n\nA\n", "\\*[A]: `foo bar`\n\nA\n"),
    (
        "*[A]: one<br>two\n\nA\n",
        "*[A]: one`<br>`{=html}two\n\nA\n",
    ),
    (
        "*[A]: ~~x~~<code><br></code><br>y\n\nA\n",
        "*[A]: ~x~`<code>`{=html}`<br>`{=html}`</code>`{=html}`<br>`{=html}y\n\nA\n",
    ),
    (
        "*[A]: `x` <code><br></code><br>y\n\nA\n",
        "*[A]: `x` `<code>`{=html}`<br>`{=html}`</code>`{=html}`<br>`{=html}y\n\nA\n",
    ),
    (
        "*[A]: <script>x</script> *em*\n\nA\n",
        "*[A]: `<script>`{=html}x`</script>`{=html} /em/\n\nA\n",
    ),
];

#[test]
fn gfm_abbreviation_expansions_match_carve_js() {
    for &(input, expected) in CASES {
        let imported = Carve::new()
            .import_from(
                input,
                ImportFormat::Gfm,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .expect("GFM import");
        assert_eq!(imported.source, expected, "{input:?}");
    }
}

#[test]
fn released_strike_and_emphasis_spellings_import_without_diagnostics() {
    for (input, expected) in [
        ("*[A]: ~~strike~~\n\nA\n", "*[A]: ~strike~\n\nA\n"),
        ("*[A]: *italic*\n\nA\n", "*[A]: /italic/\n\nA\n"),
    ] {
        let imported = Carve::new()
            .import_from(
                input,
                ImportFormat::Gfm,
                &{
                    let mut value = ImportOptions::default();
                    value.strict_losses = true;
                    value
                },
                &LossOptions::default(),
            )
            .expect("GFM import");
        assert_eq!(imported.source, expected);
        // carve#7059: construct assessments are no loss.
        assert!(
            imported
                .diagnostics
                .iter()
                .all(|entry| entry.channel == "import-assessment"),
            "{:?}",
            imported.diagnostics
        );
    }
}

#[test]
fn raw_comments_and_raw_text_tags_keep_released_spellings() {
    for (input, expected) in [
        ("<!-- c --> <code>y</code>", "`<!-- c -->`{=html} `y`"),
        (
            "<!-- <script> --> <code>y</code>",
            "`<!-- <script> -->`{=html} `y`",
        ),
        (
            "<span title=\"<!-- c -->\">x</span> <!-- d -->",
            "`<span title=\"<!-- c -->\">`{=html}x`</span>`{=html} `<!-- d -->`{=html}",
        ),
        (
            "<span title=\"<script>\">x</span> <code>y</code>",
            "`<span title=\"<script>\">`{=html}x`</span>`{=html} `y`",
        ),
        (
            "<script>a=\"<code>\";</script><del>z</del>",
            "`<script>`{=html}a=\\\"`<code>`{=html}\\\";`</script>`{=html}~z~",
        ),
    ] {
        let imported = Carve::new()
            .import_from(
                &format!("*[A]: {input}\n\nA\n"),
                ImportFormat::Gfm,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .expect("GFM import");
        assert_eq!(
            imported.source,
            format!("*[A]: {expected}\n\nA\n"),
            "{input:?}"
        );
    }
}

#[test]
fn quote_holding_only_a_definition_stays() {
    let imported = Carve::new()
        .import_from(
            "> *[A]: x\n\nA\n",
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("GFM import");
    assert_eq!(imported.source, ">\n\n*[A]: x\n\nA\n");
}
