//! carve#8687: CSS comments in the clipboard cleanup (C2-M-102), and the snippet copies and clipboard markers beside them.
use carve::api::{ImportAdapter, ImportOptions, import_document};

fn check(adapter: ImportAdapter, rows: &[(&str, &str)]) {
    let mut options = ImportOptions::default();
    options.adapter = adapter;
    for (html, expected) in rows {
        let got = import_document(html, &options).unwrap_or_else(|error| panic!("{html}: {error}"));
        assert_eq!(got.source, *expected, "{adapter:?}: {html}");
    }
}

#[test]
fn word_cleanup_keeps_comments() {
    check(
        ImportAdapter::Word,
        &[
            // a note that is the only marked paragraph
            (
                r##"<p>x<a href="#_ftn1" name="_ftnref1">[1]</a></p><p style="mso-list:l0 level1 lfo1"><span style="mso-list:Ignore">1.</span><a href="#_ftnref1" name="_ftn1">[1]</a> Note.</p>"##,
                "x[^1]\n\n[^1]: [1.]{} Note.\n",
            ),
            // a line break with an inline copy
            (
                r##"<br data-carve-snippet="1:inline:$a" style="break-before:page">"##,
                "{.page-break}\n***\n\n{{ $a }}\n",
            ),
            // a marker inside pre
            (
                r##"<pre><span data-carve-snippet="1:inline:$a">code</span></pre><p data-carve-snippet="1:block:$g" style="break-before:page"></p>"##,
                "```\ncode\n```\n\n{.page-break}\n***\n\n{{ $g }}\n",
            ),
            // a disabled declaration
            (
                r##"<!--StartFragment--><p style="color:red;/* a;font-size:12pt; */">b</p>"##,
                "{style=\"color: red; /* a;font-size:12pt; */\"}\nb\n",
            ),
            // a comment in a value
            (
                r##"<!--StartFragment--><p style="color:/* a;b */red;mso-y:1">b</p>"##,
                "{style=\"color: /* a;b */red\"}\nb\n",
            ),
            // a comment behind the last declaration
            (
                r##"<!--StartFragment--><p style="color:red;/* note */">b</p>"##,
                "{style=\"color: red; /* note */\"}\nb\n",
            ),
            // only a comment left
            (
                r##"<!--StartFragment--><p style="mso-y:1;/* note */">b</p>"##,
                "{style=\"/* note */\"}\nb\n",
            ),
            // a comment in a removed declaration
            (
                r##"<!--StartFragment--><p style="mso-/* a;b */y:1;color:red">b</p>"##,
                "{style=\"color: red\"}\nb\n",
            ),
            // a comment beside a property name
            (
                r##"<!--StartFragment--><p style="/* A:B */COLOR/* C */:Red">b</p>"##,
                "{style=\"/* A:B */color/* C */: Red\"}\nb\n",
            ),
            // two comments in a property name
            (
                r##"<!--StartFragment--><p style="CO/* A */LO/* B:C */R : Red">b</p>"##,
                "{style=\"co/* A */lo/* B:C */r: Red\"}\nb\n",
            ),
            // an unclosed comment
            (
                r##"<!--StartFragment--><p style="color:red;/* a;mso-y:1">b</p>"##,
                "{style=\"color: red; /* a;mso-y:1\"}\nb\n",
            ),
            // a comment opener in a string
            (
                r##"<!--StartFragment--><p style="font-family:'/*';mso-y:1;color:red">b</p>"##,
                "{style=\"font-family: '/*'; color: red\"}\nb\n",
            ),
            // a comment opener in parentheses
            (
                r##"<!--StartFragment--><p style="background:url(/*);mso-y:1;color:red">b</p>"##,
                "{style=\"background: url(/*); color: red\"}\nb\n",
            ),
            // a comment in a list declaration
            (
                r##"<p style="mso-list:l0 level1/* a;b */ lfo1"><span style="mso-list:/* c */Ignore">1.</span>a</p>"##,
                ". a\n",
            ),
            // a disabled list declaration
            (
                r##"<p style="/* ;mso-list:l0 level1 lfo1; */color:red">a</p>"##,
                "{style=\"/* ;mso-list:l0 level1 lfo1; */color:red\"}\na\n",
            ),
            // a marked paragraph without a list
            (
                r##"<p style="mso-list:none;mso-y:1;color:red">a</p>"##,
                "{style=\"color: red\"}\na\n",
            ),
        ],
    );
}

#[test]
fn google_docs_styles_read_past_comments() {
    check(
        ImportAdapter::GoogleDocs,
        &[
            // a disabled weight
            (
                r##"<p>x <span style="color:red;/* a;font-weight:bold; */">b</span></p>"##,
                "x [b]{style=\"color: red; /* a;font-weight:bold; */\"}\n",
            ),
            // a comment beside the property name
            (
                r##"<p>x <span style="font-weight/* a */:bold;color:red">b</span></p>"##,
                "x *b*{style=\"color: red\"}\n",
            ),
            // a comment in the value
            (
                r##"<p>x <span style="font-style:/* a;b */italic">b</span></p>"##,
                "x /b/\n",
            ),
            // a comment alone
            (
                r##"<p>x <span style="font-weight:bold;/* a */">b</span></p>"##,
                "x *b*{style=\"/* a */\"}\n",
            ),
        ],
    );
}
