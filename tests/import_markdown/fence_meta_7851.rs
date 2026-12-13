//! carve#7851: the info string after a fence's language is reported as `import-attribute-dropped`.

use carve::api::{Carve, ImportFormat, ImportOptions};

fn losses(
    input: &str,
    from: ImportFormat,
    strict: bool,
) -> (String, Vec<(String, String, usize, usize)>) {
    let mut options = ImportOptions::new(from);
    options.strict_losses = strict;
    let imported = Carve::new()
        .import_document(input, &options)
        .expect("import");
    let losses = imported
        .diagnostics
        .iter()
        .filter(|d| d.channel == "render-loss")
        .map(|d| {
            let range = d.range.as_ref().expect("range");
            (
                d.code.to_string(),
                d.severity.to_string(),
                range.start_offset,
                range.end_offset,
            )
        })
        .collect();
    (imported.source, losses)
}

type Case = (&'static str, ImportFormat, &'static [(usize, usize)]);

fn ranges(input: &str, from: ImportFormat) -> Vec<(usize, usize)> {
    losses(input, from, false)
        .1
        .into_iter()
        .map(|(code, _, start, end)| {
            assert_eq!(code, "import-attribute-dropped", "{input:?}");
            (start, end)
        })
        .collect()
}

#[test]
fn reports_the_quoted_title_with_its_range() {
    let (source, found) = losses("```js \"Zq9marker\"\nx\n```\n", ImportFormat::Gfm, false);
    assert_eq!(source, "```js\nx\n```\n");
    assert_eq!(
        found,
        [("import-attribute-dropped".into(), "warning".into(), 6, 17)]
    );
}

#[test]
fn strict_losses_makes_it_an_error() {
    let (_, found) = losses("```js \"a\"\nx\n```\n", ImportFormat::Gfm, true);
    assert_eq!(
        found,
        [("import-attribute-dropped".into(), "error".into(), 6, 9)]
    );
}

#[test]
fn ranges_cover_the_meta_in_every_host() {
    let gfm = ImportFormat::Gfm;
    let cases: [Case; 13] = [
        ("```js title=x {.k} [g]\nx\n```\n", gfm, &[(6, 22)]),
        ("```js \"a\"  \t\nx\n```\n", gfm, &[(6, 9)]),
        ("~~~js \"a\"\nx\n~~~\n", gfm, &[(6, 9)]),
        ("```  js   \"a\" \nx\n```\n", gfm, &[(10, 13)]),
        ("```js \"a\"\nx\n```\n", ImportFormat::Markdown, &[(6, 9)]),
        ("> ~~~py   ünï \"t\" [g]  \n> x\n> ~~~\n", gfm, &[(10, 23)]),
        ("- a\n\n  ``` rb title=x\n  y\n  ```\n", gfm, &[(14, 21)]),
        ("---\na: 1\n---\n\n```js \"a\"\nx\n```\n", gfm, &[(20, 23)]),
        ("p\r\n\r\n```js \"a\"\r\nx\r\n```\r\n", gfm, &[(11, 14)]),
        ("p\r\r```js \"a\"\rx\r```\r", gfm, &[(9, 12)]),
        ("```js \"a\"\nx\n", gfm, &[(6, 9)]),
        (
            "```a \"1\"\nx\n```\n\n```b\ny\n```\n\n~~~c \"3\"\nz\n~~~\n",
            gfm,
            &[(5, 8), (33, 36)],
        ),
        (
            "x[^1]\n\n[^1]: note\n\n    ```js \"a\"\n    y\n    ```\n",
            gfm,
            &[(29, 32)],
        ),
    ];
    for (input, from, expected) in cases {
        assert_eq!(ranges(input, from), expected, "{input:?}");
    }
}

#[test]
fn a_language_alone_reports_nothing() {
    for input in [
        "```js\nx\n```\n",
        "```js   \nx\n```\n",
        "```\nx\n```\n",
        "    ```js \"a\"\n",
        "`` `js \"a\"` ``\n",
    ] {
        assert!(ranges(input, ImportFormat::Gfm).is_empty(), "{input:?}");
    }
}

#[test]
fn lone_cr_frontmatter_keeps_the_line() {
    assert_eq!(
        ranges("---\ra: 1\r---\r\r```js \"a\"\rx\r```\r", ImportFormat::Gfm),
        [(20, 23)]
    );
}

#[test]
fn an_entity_separator_is_reported_without_a_range() {
    let imported = Carve::new()
        .import_document(
            "```js&#32;meta\nx\n```\n",
            &ImportOptions::new(ImportFormat::Gfm),
        )
        .expect("import");
    let losses: Vec<_> = imported
        .diagnostics
        .iter()
        .filter(|d| d.channel == "render-loss")
        .map(|d| (d.code.to_string(), d.range.is_some()))
        .collect();
    assert_eq!(losses, [("import-attribute-dropped".into(), false)]);
}

#[test]
fn an_uncalled_note_and_a_folded_abbreviation_keep_the_line() {
    let gfm = ImportFormat::Gfm;
    assert_eq!(
        ranges("[^1]: n\n    ```py \"in note\"\n    y\n    ```\n", gfm),
        [(18, 27)]
    );
    assert_eq!(
        ranges("*[A]: `one\ntwo`\n\n```js title=x\nx\n```\n", gfm),
        [(23, 30)]
    );
}
