//! carve#8653: the note pass runs first, and snippet copies, section headings and CSS comments in the page pass
//! (C2-M-122 to C2-M-124, cases CC-8836 to CC-8841).
use carve::api::{ImportAdapter, ImportOptions, Imported, import_document};

const BOTH: [ImportAdapter; 2] = [ImportAdapter::Word, ImportAdapter::GoogleDocs];

const NOTE: &str = concat!(
    r##"<p>x<a href="#_ftn1" name="_ftnref1">[1]</a></p>"##,
    r##"<p style="mso-list:l0 level1 lfo1"><span style="mso-list:Ignore">1.</span>"##,
    r##"<a href="#_ftnref1" name="_ftn1">[1]</a> Note.</p>"##,
    r##"<p style="mso-list:l0 level2 lfo1"><span style="mso-list:Ignore">a.</span>Sub</p>"##,
);
const NOTE_SOURCE: &str = "x[^1]\n\na. Sub\n\n[^1]: [1.]{} Note.\n";

fn import(html: &str, adapter: ImportAdapter) -> Imported {
    let mut options = ImportOptions::default();
    options.adapter = adapter;
    import_document(html, &options).unwrap_or_else(|error| panic!("{html}: {error}"))
}

fn check(rows: &[(&str, &str)]) {
    for (html, expected) in rows {
        for adapter in BOTH {
            let got = import(html, adapter).source;
            assert_eq!(got, *expected, "{adapter:?}: {html}");
        }
    }
}

#[test]
fn notes_are_read_before_word_lists() {
    let got = import(NOTE, ImportAdapter::Word);
    assert_eq!(got.source, NOTE_SOURCE);
    assert!(got.diagnostics.is_empty());
    let html = format!(r#"<p style="break-before:page"></p>{NOTE}"#);
    let got = import(&html, ImportAdapter::Word).source;
    assert_eq!(got, format!("{{.page-break}}\n***\n\n{NOTE_SOURCE}"));
}

#[test]
fn a_note_wrapper_keeps_the_items_below_the_note() {
    let (reference, items) = NOTE.split_once("</p>").unwrap_or_default();
    let html = format!(r#"{reference}</p><div id="ftn1">{items}</div>"#);
    let got = import(&html, ImportAdapter::Word).source;
    assert_eq!(got, "x[^1]\n\n[^1]: . Note.\n        a. Sub\n");
}

#[test]
fn snippet_copies_are_content() {
    check(&[
        (
            r#"<p data-carve-snippet="1:block:$greeting" style="break-before:page"></p>"#,
            "{.page-break}\n***\n\n{{ $greeting }}\n",
        ),
        (
            r#"<p data-carve-snippet="1:block:$g" style="break-after:page"></p>"#,
            "{{ $g }}\n\n{.page-break}\n***\n",
        ),
        (
            r#"<p style="break-before:page"><span data-carve-snippet="1:inline:$g"></span></p>"#,
            "{.page-break}\n***\n\n{{ $g }}\n",
        ),
        (
            r#"<br data-carve-snippet="1:inline:$a" style="break-before:page">"#,
            "{.page-break}\n***\n\n{{ $a }}\n",
        ),
        // No carrier is read in code, so it claims no ordinal.
        (
            r#"<pre><span data-carve-snippet="1:inline:$a">c</span></pre><p data-carve-snippet="1:block:$g" style="break-before:page"></p>"#,
            "```\nc\n```\n\n{.page-break}\n***\n\n{{ $g }}\n",
        ),
        // A carrier the importer does not read.
        (
            r#"<p data-carve-snippet="1:inline:$g" style="break-before:page"></p>"#,
            "{.page-break}\n***\n",
        ),
        (
            r#"<p data-carve-snippet="1:block:$g"></p><p data-carve-snippet="1:block:$g" style="break-before:page"></p>"#,
            "{{ $g }}\n\n{.page-break}\n***\n",
        ),
        (
            r#"<p>x<img src="u" data-carve-snippet="1:inline:$a"></p><p><span data-carve-snippet="1:inline:$g"></span><br style="break-before:page"></p>"#,
            "x{{ $a }}\n\n{.page-break}\n***\n",
        ),
    ]);
    // The paragraph becomes a list item, where no block copy is read.
    let item = r#"<p data-carve-snippet="1:block:$g" style="break-before:page;mso-list:l0 level1 lfo1"></p>"#;
    assert_eq!(
        import(item, ImportAdapter::Word).source,
        "{.page-break}\n***\n"
    );
}

#[test]
fn a_break_stands_in_front_of_the_section_of_a_heading() {
    let html = r#"<section id="s"><h1 style="break-before:page">A</h1></section>"#;
    for adapter in BOTH {
        let got = import(html, adapter);
        assert_eq!(got.source, "{.page-break}\n***\n\n{#s}\n= A\n");
        assert!(got.diagnostics.is_empty());
    }
    check(&[
        (
            r#"<p style="break-after:page">z</p><section style="break-before:page"><h1 style="break-before:page">A</h1></section>"#,
            "z\n\n{.page-break}\n***\n\n= A\n",
        ),
        (
            r#"<section style="break-after:page"><h1 style="break-before:page">A</h1></section><p>b</p>"#,
            "{.page-break}\n***\n\n= A\n\n{.page-break}\n***\n\nb\n",
        ),
        (
            r#"<section><h1>A</h1><section><h2 style="break-before:page;break-after:page">B</h2><p>c</p></section></section>"#,
            "= A\n\n{.page-break}\n***\n\n== B\n\n{.page-break}\n***\n\nc\n",
        ),
        (
            r#"<blockquote><section><h2 style="break-before:page">B</h2></section></blockquote>"#,
            "> {.page-break}\n> ***\n>\n> == B\n",
        ),
        // The empty heading is dropped, so the section opens at none.
        (
            r#"<section><h1 style="break-before:page"></h1><p>a</p></section>"#,
            ":::\n{.page-break}\n***\n\na\n:::\n",
        ),
    ]);
}

#[test]
fn css_comments_hold_no_declaration() {
    check(&[
        (
            r#"<p style="color:red;/* font-size:12pt;page-break-before:always; */">a</p>"#,
            "{style=\"color:red;/* font-size:12pt;page-break-before:always; */\"}\na\n",
        ),
        (
            r#"<p style="/* a;break-before:page">a</p>"#,
            "{style=\"/* a;break-before:page\"}\na\n",
        ),
        (
            r#"<p style="page-break-before/* a;b */:/* c */always;color:red">a</p>"#,
            "{.page-break}\n***\n\n{style=color:red}\na\n",
        ),
        (
            r#"<p style="/* it's; */break-before/**/:/* ( */page">a</p>"#,
            "{.page-break}\n***\n\na\n",
        ),
        (
            r#"<p style="font-family:'/*';break-before:page">a</p>"#,
            "{.page-break}\n***\n\n{style=\"font-family:'/*'\"}\na\n",
        ),
        (
            r#"<p style="background:url(/*);break-before:page">a</p>"#,
            "{.page-break}\n***\n\n{style=background:url(/*)}\na\n",
        ),
    ]);
}
