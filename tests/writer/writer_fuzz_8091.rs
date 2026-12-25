//! carve#8091: retain imported links when backticks cross their boundaries.
use crate::written_source::written_as;
use carve::api::{self, ImportOptions};

#[test]
fn imported_links_keep_crossing_backticks_as_text() {
    let html = "<p>intro</p><section id=\"a-a\"><h1>_<a href=\"\">`a</a>_ a`</h1></section><section id=\"a-a-2\"><h1>_<a href=\"\">`a</a>_ a`</h1></section>";
    let written = api::import_document(html, &ImportOptions::default()).expect("import succeeds");
    assert_eq!(
        written.source,
        "intro\n\n{#a-a}\n= _[\\`a]()_ a\\`\n\n{#a-a-2}\n= _[\\`a]()_ a\\`\n"
    );
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
}

#[test]
fn attribute_line_anchor_keeps_non_code_escape_rounds() {
    for (html, expected) in [
        (
            "<section id=\"Plan-2\">\n  <h1>Plan</h1>\n  <p id=\"Plan\">1.\nSee &lt;/#Plan&gt; and &lt;/#plan&gt;.</p>\n</section>",
            "{#Plan-2}\n= Plan\n\n{#Plan}\n1.\nSee \\<\\/\\#Plan> and \\<\\/\\#plan>.\n",
        ),
        (
            "<p lang=\"fr\">See &lt;/#Plan&gt; and &lt;/#plan&gt;.\n{lang=de}</p>",
            "{:fr}\nSee \\<\\/\\#Plan> and \\<\\/\\#plan>.\n{lang=de}\n",
        ),
        (
            "<section id=\"Getting-Started-Jump-to-not\">\n  <h1>Getting Started\nJump to &lt;/#Getting-Started&gt;, not &lt;/#getting-started&gt;.</h1>\n</section>",
            "{#Getting-Started-Jump-to-not}\n= Getting Started\n  Jump to \\<\\/\\#Getting-Started>, not \\<\\/\\#getting-started>.\n",
        ),
    ] {
        let written =
            api::import_document(html, &ImportOptions::default()).expect("import succeeds");
        assert_eq!(written_as(&written.source, expected), expected, "{html}");
    }
}
