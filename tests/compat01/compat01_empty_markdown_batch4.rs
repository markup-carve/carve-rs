//! Complete target pins for preserved 0.1.14 empty Markdown destinations.
use carve::api::{self, Carve, FormatOptions, MarkdownImportOptions, RenderOptions};

fn imported(input: &str) -> carve::api::Imported {
    Carve::new()
        .import_document(input, MarkdownImportOptions::default())
        .expect("import")
}

// link: imports\_as\_the\_expected\_bytes
#[test]
fn compat01_empty_0_source() {
    let imported = imported("a [x]() b\n");
    assert_eq!(imported.source, "a [x]() b\n");
}

// link: both\_exits\_render\_alike
#[test]
fn compat01_empty_0_both() {
    let imported = imported("a [x]() b\n");
    let expected = "<p>a <a href=\"\">x</a> b</p>";
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("complete output"),
        expected
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("complete output"),
        expected
    );
}

// link: the\_import\_is\_a\_fixed\_point\_of\_fmt
#[test]
fn compat01_empty_0_fmt() {
    let imported = imported("a [x]() b\n");
    assert_eq!(
        Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .expect("complete output"),
        "a [x]() b\n"
    );
}

// angle\_brackets: imports\_as\_the\_expected\_bytes
#[test]
fn compat01_empty_1_source() {
    let imported = imported("[z](<>)\n");
    assert_eq!(imported.source, "[z]()\n");
}

// angle\_brackets: both\_exits\_render\_alike
#[test]
fn compat01_empty_1_both() {
    let imported = imported("[z](<>)\n");
    let expected = "<p><a href=\"\">z</a></p>";
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("complete output"),
        expected
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("complete output"),
        expected
    );
}

// angle\_brackets: the\_import\_is\_a\_fixed\_point\_of\_fmt
#[test]
fn compat01_empty_1_fmt() {
    let imported = imported("[z](<>)\n");
    assert_eq!(
        Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .expect("complete output"),
        "[z]()\n"
    );
}

// whitespace\_only: both\_exits\_render\_alike
#[test]
fn compat01_empty_2_both() {
    let imported = imported("[*s*](< >)\n");
    let expected = "<p><a href=\"%20\"><em>s</em></a></p>";
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("complete output"),
        expected
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("complete output"),
        expected
    );
}

// whitespace\_only: the\_import\_is\_a\_fixed\_point\_of\_fmt
#[test]
fn compat01_empty_2_fmt() {
    let imported = imported("[*s*](< >)\n");
    assert_eq!(
        Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .expect("complete output"),
        "[/s/](%20)\n"
    );
}

// image: imports\_as\_the\_expected\_bytes
#[test]
fn compat01_empty_3_source() {
    let imported = imported("![y]()\n");
    assert_eq!(imported.source, "![y]()\n");
}

// image: both\_exits\_render\_alike
#[test]
fn compat01_empty_3_both() {
    let imported = imported("![y]()\n");
    let expected = "<img src=\"\" alt=\"y\">";
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("complete output"),
        expected
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("complete output"),
        expected
    );
}

// image: the\_import\_is\_a\_fixed\_point\_of\_fmt
#[test]
fn compat01_empty_3_fmt() {
    let imported = imported("![y]()\n");
    assert_eq!(
        Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .expect("complete output"),
        "![y]()\n"
    );
}

// link\_with\_a\_title: imports\_as\_the\_expected\_bytes
#[test]
fn compat01_empty_4_source() {
    let imported = imported("[q](<> \"t q\")\n");
    assert_eq!(imported.source, "[q]( \"t q\")\n");
}

// link\_with\_a\_title: both\_exits\_render\_alike
#[test]
fn compat01_empty_4_both() {
    let imported = imported("[q](<> \"t q\")\n");
    let expected = "<p><a href=\"\" title=\"t q\">q</a></p>";
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("complete output"),
        expected
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("complete output"),
        expected
    );
}

// link\_with\_a\_title: the\_import\_is\_a\_fixed\_point\_of\_fmt
#[test]
fn compat01_empty_4_fmt() {
    let imported = imported("[q](<> \"t q\")\n");
    assert_eq!(
        Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .expect("complete output"),
        "[q]( \"t q\")\n"
    );
}

// image\_with\_a\_title: imports\_as\_the\_expected\_bytes
#[test]
fn compat01_empty_5_source() {
    let imported = imported("![a *b* `c` [d](u)](<> (paren))\n");
    assert_eq!(imported.source, "![a b c d]( \"paren\")\n");
}

// image\_with\_a\_title: both\_exits\_render\_alike
#[test]
fn compat01_empty_5_both() {
    let imported = imported("![a *b* `c` [d](u)](<> (paren))\n");
    let expected = "<img src=\"\" alt=\"a b c d\" title=\"paren\">";
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("complete output"),
        expected
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("complete output"),
        expected
    );
}

// image\_with\_a\_title: the\_import\_is\_a\_fixed\_point\_of\_fmt
#[test]
fn compat01_empty_5_fmt() {
    let imported = imported("![a *b* `c` [d](u)](<> (paren))\n");
    assert_eq!(
        Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .expect("complete output"),
        "![a b c d]( \"paren\")\n"
    );
}

// quoted\_empty\_title: both\_exits\_render\_alike
#[test]
fn compat01_empty_6_both() {
    let imported = imported("> [a](/u\n>\"\")\n");
    let expected = "<blockquote><p><a href=\"/u\" title=\"\">a</a></p></blockquote>";
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("complete output"),
        expected
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("complete output"),
        expected
    );
}

// quoted\_empty\_title: the\_import\_is\_a\_fixed\_point\_of\_fmt
#[test]
fn compat01_empty_6_fmt() {
    let imported = imported("> [a](/u\n>\"\")\n");
    assert_eq!(
        Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .expect("complete output"),
        "> [a](/u \"\")\n"
    );
}

// quoted\_quote\_destination: both\_exits\_render\_alike
#[test]
fn compat01_empty_7_both() {
    let imported = imported("> [a](\n> \"\")\n");
    let expected = "<blockquote><p><a href=\"&quot;&quot;\" title=\"\">a</a></p></blockquote>";
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("complete output"),
        expected
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("complete output"),
        expected
    );
}

// quoted\_quote\_destination: the\_import\_is\_a\_fixed\_point\_of\_fmt
#[test]
fn compat01_empty_7_fmt() {
    let imported = imported("> [a](\n> \"\")\n");
    assert_eq!(
        Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .expect("complete output"),
        "> [a](\"\" \"\")\n"
    );
}

// an\_empty\_title: both\_exits\_render\_alike
#[test]
fn compat01_empty_8_both() {
    let imported = imported("[q](<> \"\")\n");
    let expected = "<p><a href=\"\" title=\"\">q</a></p>";
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("complete output"),
        expected
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("complete output"),
        expected
    );
}

// an\_empty\_title: the\_import\_is\_a\_fixed\_point\_of\_fmt
#[test]
fn compat01_empty_8_fmt() {
    let imported = imported("[q](<> \"\")\n");
    assert_eq!(
        Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .expect("complete output"),
        "[q]( \"\")\n"
    );
}

// a\_reference\_with\_a\_title: imports\_as\_the\_expected\_bytes
#[test]
fn compat01_empty_9_source() {
    let imported = imported("[w][r]\n\n[r]: <> \"t\"\n");
    assert_eq!(imported.source, "[w]( \"t\")\n");
}

// a\_reference\_with\_a\_title: both\_exits\_render\_alike
#[test]
fn compat01_empty_9_both() {
    let imported = imported("[w][r]\n\n[r]: <> \"t\"\n");
    let expected = "<p><a href=\"\" title=\"t\">w</a></p>";
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("complete output"),
        expected
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("complete output"),
        expected
    );
}

// a\_reference\_with\_a\_title: the\_import\_is\_a\_fixed\_point\_of\_fmt
#[test]
fn compat01_empty_9_fmt() {
    let imported = imported("[w][r]\n\n[r]: <> \"t\"\n");
    assert_eq!(
        Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .expect("complete output"),
        "[w]( \"t\")\n"
    );
}
