//! carve#8617: the page pass of the `word` and `google-docs` adapters (C2-M-122 to C2-M-124). The rows are the clause cases
//! CC-8748 to CC-8765 and CC-8775 to CC-8777; their Word inputs are typed by hand, not captured from Word.
use carve::api::{ImportAdapter, ImportOptions, Imported, import_document};

struct Row {
    id: &'static str,
    adapter: ImportAdapter,
    raw_html: bool,
    html: &'static str,
    source: &'static str,
    codes: &'static [&'static str],
}

fn import(html: &str, adapter: ImportAdapter, raw_html: bool) -> Imported {
    let mut options = ImportOptions::default();
    options.adapter = adapter;
    options.raw_html = raw_html;
    import_document(html, &options).unwrap_or_else(|error| panic!("{html}: {error}"))
}

fn source(html: &str, adapter: ImportAdapter) -> String {
    import(html, adapter, false).source
}

const ROWS: &[Row] = &[
    Row {
        id: "CC-8748",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<!--StartFragment--><p class=MsoNormal>One</p><span><br clear=all style="mso-special-character:line-break;page-break-before:always"></span><p class=MsoNormal>Two</p><!--EndFragment-->"#,
        source: "One\n\n{.page-break}\n***\n\nTwo\n",
        codes: &["import-element-dropped", "import-element-dropped"],
    },
    Row {
        id: "CC-8749",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<p>One</p><p class=MsoNormal><b><span lang=EN-US style="font-size:12.0pt"><br clear=all style="mso-special-character:line-break;page-break-before:always"></span></b><o:p></o:p></p><p>Two</p>"#,
        source: "One\n\n{.page-break}\n***\n\nTwo\n",
        codes: &[],
    },
    Row {
        id: "CC-8750",
        adapter: ImportAdapter::GoogleDocs,
        raw_html: false,
        html: r#"<b id="docs-internal-guid-1" style="font-weight:normal"><p>One</p><p style="break-before:page;line-height:1.38">Two</p></b>"#,
        source: "One\n\n{.page-break}\n***\n\n{style=line-height:1.38}\nTwo\n",
        codes: &[],
    },
    Row {
        id: "CC-8751",
        adapter: ImportAdapter::Generic,
        raw_html: false,
        html: r#"<p>One</p><p style="break-before:page">Two</p>"#,
        source: "One\n\n{style=break-before:page}\nTwo\n",
        codes: &[],
    },
    Row {
        id: "CC-8752",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<h1 style="page-break-after:always">One</h1><p style="break-after:page">Two</p><p>Three</p>"#,
        source: "= One\n\n{.page-break}\n***\n\nTwo\n\n{.page-break}\n***\n\nThree\n",
        codes: &[],
    },
    Row {
        id: "CC-8753",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<p style="page-break-before:always;page-break-before:auto">One</p><p style="BREAK-BEFORE: Page ! important; break-before:auto; color:red">Two</p><p style="page-break-before:left">Three</p>"#,
        source: "{style=page-break-before:always;page-break-before:auto}\nOne\n\n{.page-break}\n***\n\n{style=color:red}\nTwo\n\n{style=page-break-before:left}\nThree\n",
        codes: &[],
    },
    Row {
        id: "CC-8754",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<p>A</p><hr style="page-break-before:always"><p>B</p><hr class="x" style="page-break-before:always;page-break-after:always;color:red"><p>C</p>"#,
        source: "A\n\n{.page-break}\n***\n\nB\n\n{.x .page-break style=color:red}\n***\n\nC\n",
        codes: &[],
    },
    Row {
        id: "CC-8755",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<table><tr><td><p style="page-break-before:always">a</p></td><td>b</td></tr></table>"#,
        source: "| a | b |\n",
        codes: &["structure-unspellable"],
    },
    Row {
        id: "CC-8756",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<p>One<br style="page-break-before:always">Two</p>"#,
        source: "One\\\nTwo\n",
        codes: &["field-unspellable"],
    },
    Row {
        id: "CC-8757",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<ol><li>a</li><li style="page-break-before:always">b</li><li><p>c</p><p style="page-break-before:always">d</p></li></ol>"#,
        source: ". a\n\n.{style=page-break-before:always} b\n\n. c\n\n  {.page-break}\n  ***\n\n  d\n",
        codes: &[],
    },
    Row {
        id: "CC-8758",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<p style="mso-list:l0 level1 lfo1"><span style="mso-list:Ignore">1.</span>a</p><p style="page-break-before:always;mso-list:l0 level1 lfo1"><span style="mso-list:Ignore">2.</span>b</p>"#,
        source: ". a\n\n{.page-break}\n***\n\n{start=2}\n. b\n",
        codes: &[],
    },
    Row {
        id: "CC-8759",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: "<p style=\"page-break-after:always\">One</p>\n<p style=\"page-break-before:always\">Two</p>",
        source: "One\n\n{.page-break}\n***\n\nTwo\n",
        codes: &[],
    },
    Row {
        id: "CC-8760",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<p>One</p><div id="x" style="page-break-before:always"></div><p>Two</p>"#,
        source: "One\n\n{.page-break}\n***\n\n{#x}\n:::\n\n:::\n\nTwo\n",
        codes: &[],
    },
    Row {
        id: "CC-8761",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r##"<p>Data<a href="#_ftn1" name="_ftnref1">[1]</a></p><br style="page-break-before:always"><hr><div id="ftn1"><p><a href="#_ftnref1" name="_ftn1">[1]</a> Note.</p></div>"##,
        source: "Data[^1]\n\n[^1]: Note.\n",
        codes: &[],
    },
    Row {
        id: "CC-8762",
        adapter: ImportAdapter::Word,
        raw_html: true,
        html: r#"<p>One</p><div style="page-break-before:always"><!-- keep --></div><p>Two</p>"#,
        source: "One\n\n{.page-break}\n***\n\n```=html\n<!-- keep -->\n```\n\nTwo\n",
        codes: &[],
    },
    Row {
        id: "CC-8763",
        adapter: ImportAdapter::GoogleDocs,
        raw_html: false,
        html: r#"One<br style="page-break-before:always">Two"#,
        source: "One\n\n{.page-break}\n***\n\nTwo\n",
        codes: &[],
    },
    Row {
        id: "CC-8764",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<p style="background:url(a;page-break-before:always;b);color:red">One</p><p style="font-family:'a;b';page-break-before:always">Two</p>"#,
        source: "{style=background:url(a;page-break-before:always;b);color:red}\nOne\n\n{.page-break}\n***\n\n{style=\"font-family:'a;b'\"}\nTwo\n",
        codes: &[],
    },
    Row {
        id: "CC-8765",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<div><p>One</p></div><div class="WordSection2"><p style="page-break-before:always"></p><p><br style="page-break-before:always"></p></div><blockquote><p style="page-break-before:always">Two</p></blockquote>"#,
        source: ":::\nOne\n:::\n\n{.page-break}\n***\n\n{.page-break}\n***\n\n> {.page-break}\n> ***\n>\n> Two\n",
        codes: &[],
    },
    Row {
        id: "CC-8775",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<p style="break-after:page">One</p><hr style="break-before:page;break-after:page"><p style="break-before:page">Two</p>"#,
        source: "One\n\n{.page-break}\n***\n\nTwo\n",
        codes: &[],
    },
    Row {
        id: "CC-8776",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<p>One</p><hr style="break-before:page;break-before:auto"><p>Two</p>"#,
        source: "One\n\n{style=break-before:page;break-before:auto}\n***\n\nTwo\n",
        codes: &[],
    },
    Row {
        id: "CC-8777",
        adapter: ImportAdapter::Word,
        raw_html: false,
        html: r#"<table><tr><td>a</td><td><p><br style="page-break-before:always"></p></td></tr></table>"#,
        source: "| a | |\n",
        codes: &[
            "import-whitespace-normalized",
            "import-attribute-dropped",
            "import-structure-repaired",
        ],
    },
];

#[test]
fn clause_cases() {
    for row in ROWS {
        let got = import(row.html, row.adapter, row.raw_html);
        assert_eq!(got.source, row.source, "{}", row.id);
        let codes: Vec<_> = got.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert_eq!(codes, row.codes, "{}", row.id);
    }
}

#[test]
fn other_adapters_keep_the_declaration() {
    for adapter in [
        ImportAdapter::Generic,
        ImportAdapter::Tiptap,
        ImportAdapter::Prosemirror,
        ImportAdapter::Ckeditor,
        ImportAdapter::Tinymce,
    ] {
        let got = source(r#"<p style="break-before:page">Two</p>"#, adapter);
        assert_eq!(got, "{style=break-before:page}\nTwo\n", "{adapter:?}");
    }
}

#[test]
fn sibling_shapes() {
    let rows = [
        (
            r#"<p style="break-after:page">One</p><p><br style="page-break-before:always"></p><p>Two</p>"#,
            "One\n\n{.page-break}\n***\n\nTwo\n",
        ),
        (
            r#"<hr style="break-after:page"><p style="break-before:page">B</p>"#,
            "{.page-break}\n***\n\nB\n",
        ),
        (
            r#"<p style="break-after:page">A</p><!-- c --><hr class="x" style="break-before:page"><p>B</p>"#,
            "A\n\n{.x .page-break}\n***\n\nB\n",
        ),
        (
            r#"<hr style="break-before:auto">"#,
            "{style=break-before:auto}\n***\n",
        ),
        (
            r#"<p class=MsoNormal>A</p><p style="mso-list:l0 level1 lfo1;break-before:page"></p>"#,
            "A\n\n{.page-break}\n***\n",
        ),
        (
            r#"<section role="heading"><p style="break-before:page">B</p></section>"#,
            "{role=heading}\n:::\n{.page-break}\n***\n\nB\n:::\n",
        ),
        (
            r#"<p style="break-before:page!important;color:red !important">B</p>"#,
            "{.page-break}\n***\n\n{style=\"color:red !important\"}\nB\n",
        ),
    ];
    for (html, expected) in rows {
        assert_eq!(source(html, ImportAdapter::Word), expected, "{html}");
    }
}

#[test]
fn a_note_in_a_word_list_keeps_its_items() {
    let html = concat!(
        r##"<p>x<a href="#_ftn1" name="_ftnref1">[1]</a></p>"##,
        r##"<p style="mso-list:l0 level1 lfo1"><span style="mso-list:Ignore">1.</span>"##,
        r##"<a href="#_ftnref1" name="_ftn1">[1]</a> Note.</p>"##,
        r##"<p style="mso-list:l0 level2 lfo1"><span style="mso-list:Ignore">a.</span>Sub</p>"##,
    );
    let got = source(html, ImportAdapter::Word);
    assert_eq!(got, "x[^1]\n\n[^1]: Note.\n\n  a. Sub\n");
}

#[test]
fn flows_of_descriptions_and_sections() {
    let html = concat!(
        r#"<dl><dt>t</dt><dd><p>a</p><p style="break-before:page">b</p></dd></dl>"#,
        r#"<article><p>c</p><p style="break-before:page">d</p></article>"#,
    );
    let got = source(html, ImportAdapter::Word);
    assert_eq!(got.matches("{.page-break}").count(), 2, "{got}");
}

#[test]
fn places_without_a_break_read_as_without_the_pass() {
    for html in [
        r#"<figure><img src="x" alt="x"><figcaption style="break-before:page">c</figcaption></figure>"#,
        r#"<details><summary style="break-before:page">s</summary><p>a</p></details>"#,
        r#"<div role="heading" aria-level="7"><span style="break-before:page">h</span></div>"#,
        r#"<table><caption><p style="break-before:page">c</p></caption><tr><td>a</td></tr></table>"#,
        r#"<p style="break-before:avoid">a</p>"#,
        r#"<table><tr><td>a</td><td><p><br style="page-break-before:always"></p></td></tr></table>"#,
    ] {
        let generic = source(html, ImportAdapter::Generic);
        assert_eq!(source(html, ImportAdapter::Word), generic, "{html}");
    }
}
