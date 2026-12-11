//! 0.1 GFM importer assertions, batch 6. Each test names the 0.1 test it ports;
//! the outputs match carve-js main (`import/test/gfm-batch6-port.test.ts`).

use carve::api::{Carve, Entry, ImportFormat, ImportOptions};

fn import(source: &str, strict: bool) -> Result<(String, Vec<Entry>), carve::api::Error> {
    let opts = {
        let mut value = ImportOptions::new(ImportFormat::Gfm);
        value.strict_losses = strict;
        value
    };
    Carve::new()
        .import_document(source, &opts)
        .map(|imported| (imported.source, imported.diagnostics))
}

fn gfm(source: &str) -> String {
    import(source, false).unwrap().0
}

fn html(source: &str) -> String {
    carve::render(&gfm(source), &carve::RenderOptions::default())
}

const BOX: &str = "<input type=\"checkbox\"";

// Port of tests/a_raw_span_ending_a_line_in_whitespace_is_degraded.rs in Rust 0.1.14 (carve#7088).
#[test]
fn a_raw_span_ending_a_line_in_whitespace_is_trimmed_and_reported() {
    let trimmed = |input: &str| -> Vec<usize> {
        let (_, rows) = import(input, false).unwrap();
        rows.iter()
            .filter(|row| row.code == "raw-span-whitespace-trimmed")
            .map(|row| {
                assert_eq!(row.severity, "warning");
                assert_eq!(row.channel, "render-loss");
                let start = row.range.as_ref().unwrap().start_offset;
                input[..start].matches('\n').count() + 1
            })
            .collect()
    };
    assert_eq!(
        gfm("<a href=\"foo  \nbar\">\n"),
        "`<a href=\"foo\nbar\">`{=html}\n"
    );
    assert_eq!(trimmed("<a href=\"foo  \nbar\">\n"), [1]);
    assert_eq!(trimmed("intro\n\n<a href=\"foo  \nbar\">\n"), [3]);
    assert_eq!(trimmed("<a href=\"foo\t\nbar\">\n"), [1]);
    assert_eq!(trimmed("[a]: /x\n\n<a href=\"foo  \nbar\">\n"), [3]);
    assert_eq!(trimmed("---\nk: v\n---\n<a href=\"foo  \nbar\">\n"), [4]);
    assert!(trimmed("x <a href=\"foo  bar\"> y\n").is_empty());
    assert!(trimmed("x <a href=\"foo\">\n").is_empty());
    // carve#7720 ruling B: only HTML and BBCode refuse under strictLosses; GFM marks the loss an error.
    let (_, strict) = import("<a href=\"foo  \nbar\">\n", true).unwrap();
    let severities: Vec<_> = strict
        .iter()
        .filter(|row| row.code == "raw-span-whitespace-trimmed")
        .map(|row| row.severity.as_str())
        .collect();
    assert_eq!(severities, ["error"]);
    for i in 0..500 {
        let pad = format!(
            "{}{}",
            " ".repeat(1 + i % 3),
            if i % 2 == 0 { "" } else { "\t" }
        );
        let lead = "> ".repeat(i % 3);
        let input = format!("{lead}w{i} <a title=\"t{i}{pad}\n{lead}u{i}\">\n");
        assert_eq!(
            gfm(&input),
            format!("{lead}w{i} `<a title=\"t{i}\n{lead}u{i}\">`{{=html}}\n")
        );
        assert_eq!(trimmed(&input), [1]);
    }
}

// Port of tests/a_task_box_is_read_only_where_the_extension_reaches.rs in Rust 0.1.14
// (carve#7080, carve-rs#5020), with the container scope ruled out by carve-js#6112:
// a box is read on a list item in any container (carve#7418).
#[test]
fn a_task_box_is_read_on_a_list_item_in_any_container() {
    let text = |input: &str, source: &str, item: &str| {
        assert_eq!(gfm(input), source, "{input:?}");
        let out = html(input);
        assert!(!out.contains(BOX), "{input:?}: {out}");
        assert!(out.contains(item), "{input:?}: {out}");
    };
    let boxed = |input: &str, source: &str| {
        assert_eq!(gfm(input), source, "{input:?}");
        let out = html(input);
        assert!(out.contains(BOX), "{input:?}: {out}");
    };
    boxed("> - [ ] foo\n", "> - [ ] foo\n");
    boxed("> - [x] foo\n", "> - [x] foo\n");
    boxed("- - [ ] foo\n", "- - [ ] foo\n");
    boxed("- - [x] foo\n", "- - [x] foo\n");
    boxed("> - a\n>   - [ ] foo\n", "> - a\n>   - [ ] foo\n");
    boxed("1. - [ ] foo\n", ". - [ ] foo\n");
    boxed("> 1. [x] foo\n", "> . [x] foo\n");
    boxed("- > - [x] foo\n", "- > - [x] foo\n");
    boxed("- > 1. [x] foo\n", "- > . [x] foo\n");
    boxed("-\n  [x] foo\n", "- [x] foo\n");
    boxed("> - [x] \u{a0}\n", "> - [x] \u{a0}\n");
    text("- [ ]\n", "- [ ]\n", "<li>[ ]</li>");
    text("- [x]\n", "- [x]\n", "<li>[x]</li>");
    text("> - [ ] \n", "> - [ ]\n", "<li>[ ]</li>");
    text("- - [x] \n", "- - [x]\n", "<li>[x]</li>");
    text("- [ ]\n  foo\n", "- [ ]\n  foo\n", "<li>[ ]\nfoo</li>");
    text(
        "> - [ ]\n>   foo\n",
        "> - [ ]\n>   foo\n",
        "<li>[ ]\nfoo</li>",
    );
    text("- [\t] foo\n", "- [\t] foo\n", "<li>[\t] foo</li>");
    text("> - [\t] foo\n", "> - [\t] foo\n", "<li>[\t] foo</li>");
    text("> - foo\n", "> - foo\n", "<li>foo</li>");
    text("> - a [ ] b\n", "> - a [ ] b\n", "<li>a [ ] b</li>");
    assert_eq!(html("- [ ]\n"), "<ul>\n  <li>[ ]</li>\n</ul>");
    assert_eq!(
        html("> - [x] foo\n"),
        "<blockquote>\n  <ul class=\"task-list\">\n    <li data-task-state=\"x\" class=\"task\" \
         style=\"list-style: none\"><input type=\"checkbox\" checked disabled aria-label=\"foo\"> \
         foo</li>\n  </ul>\n</blockquote>"
    );
    for input in [
        "- [ ] foo\n",
        "   - [ ] foo\n",
        "- a\n  - [ ] foo\n",
        "- a\n  - b\n    - [ ] foo\n",
        "- - a\n    - [ ] foo\n",
        "1. a\n   - [ ] foo\n",
    ] {
        assert!(
            html(input).contains(&format!("{BOX} disabled aria-label=\"foo\">")),
            "{input:?}"
        );
    }
    let leads = [
        "> - ", "> > - ", "- - ", "1. - ", "- - - ", "- > - ", "* + ", ">  - ", "> 1. ", "- > 1) ",
        "- ",
    ];
    for i in 0..550 {
        let lead = leads[i % leads.len()];
        let state = [" ", "x", "X"][i % 3];
        let checked = if state == " " { "" } else { " checked" };
        let out = html(&format!("{lead}[{state}] w{i}\n"));
        assert!(
            out.contains(&format!("{BOX}{checked} disabled aria-label=\"w{i}\">")),
            "{lead:?} {state:?}: {out}"
        );
        assert!(html(&format!("{lead}[{state}]\tw{i}\n")).contains(BOX));
        assert!(!html(&format!("{lead}[{state}]w{i}\n")).contains(BOX));
        assert!(!html(&format!("{lead}[\t] w{i}\n")).contains(BOX));
    }
}

// Port of tests/a_markdown_line_keeps_a_trailing_form_feed.rs in Rust 0.1.14 (carve#7076).
#[test]
fn a_markdown_line_keeps_a_trailing_form_feed() {
    assert_eq!(gfm("a\x0c\n"), "a\x0c\n");
    assert_eq!(gfm("- a\x0c\n- b\x0c\n"), "- a\x0c\n- b\x0c\n");
    assert_eq!(gfm("> a\x0c\n"), "> a\x0c\n");
    assert_eq!(html("a\x0c\n"), "<p>a\x0c</p>");
    assert_eq!(
        gfm("| a | b |\n|---|---|\n| c\x0c | d |\n"),
        gfm("| a | b |\n|---|---|\n| c | d |\n")
    );
    for i in 0..500 {
        let lead = ["", "> ", "- ", "> - ", "1. "][i % 5];
        let out = ["", "> ", "- ", "> - ", ". "][i % 5];
        let ff = "\x0c".repeat(1 + i % 2);
        assert_eq!(
            gfm(&format!("{lead}w{i}{ff}\n")),
            format!("{out}w{i}{ff}\n")
        );
    }
}

// Port of tests/a_markdown_link_with_an_empty_destination_is_its_text.rs in Rust 0.1.14 (carve#7071).
#[test]
fn an_explicit_empty_link_title_is_kept() {
    assert_eq!(gfm("[q](<> \"\")\n"), "[q]( \"\")\n");
    assert_eq!(gfm("> [a](/u\n>\"\")\n"), "> [a](/u \"\")\n");
    assert_eq!(
        html("[q](<> \"\")\n"),
        "<p><a href=\"\" title=\"\">q</a></p>"
    );
    assert_eq!(
        html("> [a](/u\n>\"\")\n"),
        "<blockquote><p><a href=\"/u\" title=\"\">a</a></p></blockquote>"
    );
    assert_eq!(gfm("[a]( ())\n"), "[a](())\n");
    assert_eq!(gfm("[a](/u)\n"), "[a](/u)\n");
    for i in 0..500 {
        let title = ["\"\"", "''", "()"][i % 3];
        let image = if i % 2 == 0 { "!" } else { "" };
        assert_eq!(
            gfm(&format!("{image}[w{i}](/u{i} {title})\n")),
            format!("{image}[w{i}](/u{i} \"\")\n")
        );
        assert_eq!(
            gfm(&format!("> {image}[w{i}](/u{i}\n> {title})\n")),
            format!("> {image}[w{i}](/u{i} \"\")\n")
        );
    }
}

// Port of tests/AMarkdownDestinationKeepsWhatCarveReadsLiterallyTest.php in PHP 0.1.18 (carve#7028).
#[test]
fn an_escaped_ampersand_in_a_destination_stays_literal() {
    for input in ["[a](<a\\&lt;b>)\n", "[a](a\\&lt;b)\n"] {
        assert_eq!(gfm(input), "[a](a&lt;b)\n", "{input:?}");
        assert_eq!(html(input), "<p><a href=\"a&amp;lt;b\">a</a></p>");
    }
    assert_eq!(
        gfm("[a](a\\&lt;b \"t\\&lt;\")\n"),
        "[a](a&lt;b \"t&lt;\")\n"
    );
    assert_eq!(gfm("[a]\n\n[a]: a\\&lt;b\n"), "[a]\n\n[a]: a&lt;b\n");
    let references = ["&lt;", "&amp;", "&#60;", "&quot;", "&copy;"];
    for i in 0..500 {
        let reference = references[i % references.len()];
        let lead = ["", "> ", "- "][i % 3];
        let image = if i % 2 == 0 { "!" } else { "" };
        let input = format!("{lead}{image}[w{i}](<a\\{reference}b{i}>)\n");
        assert_eq!(
            gfm(&input),
            format!("{lead}{image}[w{i}](a{reference}b{i})\n"),
            "{input:?}"
        );
    }
}

// Port of tests/TestCase/Converter/AMarkdownGithubAlertImportsAsAnAdmonitionTest.php in PHP 0.1.18 and
// test/a-markdown-github-alert-imports-as-an-admonition.test.ts in JS 0.1.17 (carve#7027).
#[test]
fn a_github_alert_keeps_the_0_1_boundary() {
    assert_eq!(gfm("> \\[!NOTE]\n> x\n"), "> [!NOTE]\n> x\n");
    assert_eq!(
        html("> \\[!NOTE]\n> x\n"),
        "<blockquote><p>[!NOTE]\nx</p></blockquote>"
    );
    assert_eq!(gfm(">  [!NOTE]\n> x\n"), "::: note\nx\n:::\n");
    assert_eq!(gfm("> [!NOTE] \n> x\n"), "::: note\nx\n:::\n");
    assert_eq!(gfm("> [!NOTE]\t\n> x\n"), "::: note\nx\n:::\n");
    assert_eq!(gfm("> [!TIP]  \n> x\n"), "> [!TIP]\\\n> x\n");
    assert_eq!(
        html("> [!TIP]  \n> x\n"),
        "<blockquote><p>[!TIP]<br>\nx</p></blockquote>"
    );
    assert_eq!(gfm("> [!TIP]\t  \n> x\n"), "> [!TIP]\t\\\n> x\n");
    assert_eq!(gfm("a\t  \nb\n"), "a\t\\\nb\n");
    for (input, quote) in [
        ("> [!NOTE]\n", "> [!NOTE]\n"),
        (">\n> [!NOTE]\n> x\n", "> [!NOTE]\n> x\n"),
        ("> > [!NOTE]\n> > x\n", "> > [!NOTE]\n> > x\n"),
        ("- > [!NOTE]\n  > x\n", "- > [!NOTE]\n  > x\n"),
    ] {
        assert_eq!(gfm(input), quote, "{input:?}");
    }
    let kinds = [
        ("NOTE", "note"),
        ("TIP", "tip"),
        ("IMPORTANT", "info"),
        ("WARNING", "warning"),
        ("CAUTION", "danger"),
    ];
    for i in 0..500 {
        let (kind, mapped) = kinds[i % kinds.len()];
        assert_eq!(
            gfm(&format!(">  [!{kind}]\n> body{i}\n")),
            format!("::: {mapped}\nbody{i}\n:::\n")
        );
        assert_eq!(
            gfm(&format!("> [!{kind}]  \n> body{i}\n")),
            format!("> [!{kind}]\\\n> body{i}\n")
        );
    }
}

// Port of tests/a_lone_tilde_keeps_its_markdown_strike.rs in Rust 0.1.14,
// case a_strike_holding_a_lone_tilde_survives_the_markdown_round_trip (carve-rs#5022).
#[test]
fn a_strike_holding_a_lone_tilde_stays_a_strike() {
    assert_eq!(gfm("~~a </#x~>y> b~~\n"), "{-a \\</\\#x~>y> b-}\n");
    assert_eq!(
        html("~~a </#x~>y> b~~\n"),
        "<p><del>a &lt;/#x~&gt;y&gt; b</del></p>"
    );
    assert_eq!(gfm("~~a x~ b~~\n"), "{-a x~ b-}\n");
    assert_eq!(gfm("~a x~~ b~\n"), "{-a x~~ b-}\n");
    assert_eq!(gfm("~~a x~ b *c*\n"), "~~a x~ b /c/\n");
    let many = vec!["~~a x~ b~~"; 40].join(" ");
    assert_eq!(
        gfm(&format!("{many}\n")),
        format!("{}\n", vec!["{-a x~ b-}"; 40].join(" "))
    );
    assert_eq!(gfm("a \\~~b x~ c~\n"), "a ~{-b x-} c~\n");
    for i in 0..500 {
        let lead = ["", "> ", "- ", "1. ", "# "][i % 5];
        let out = ["", "> ", "- ", ". ", "= "][i % 5];
        let inner = ["x~ y", "</#x~>y>", "a~"][i % 3];
        assert_eq!(
            gfm(&format!("{lead}~~a {inner} b{i}~~\n")),
            format!("{out}{{-a {} b{i}-}}\n", inner.replace("</#", "\\</\\#")),
            "{i}"
        );
    }
}
