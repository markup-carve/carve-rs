//! C2-M-023, C2-B-197: an image whose alt text wraps is no block image (carve#7516).

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

const HINT: &str = "import-whitespace-normalized";

fn check(from: ImportFormat, input: &str, source: &str, codes: &[&str]) {
    let result = Carve::default()
        .import_from(
            input,
            from,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect(input);
    let found: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.channel != "import-assessment")
        .map(|d| d.code.as_str())
        .collect();
    assert_eq!(result.source, source, "{input}");
    assert_eq!(found, codes, "{input}");
}

fn html(input: &str, source: &str, codes: &[&str]) {
    check(ImportFormat::Html, input, source, codes);
}

#[test]
fn markdown_and_djot_keep_the_line_break() {
    use ImportFormat::{Djot, Gfm, Markdown};
    for from in [Gfm, Markdown, Djot] {
        for input in [
            "![a\nb](/o)\n",
            "x ![a\nb](/o) y\n",
            "- ![a\n  b](/o)\n- x\n",
        ] {
            check(from, input, input, &[]);
        }
    }
    for from in [Gfm, Markdown] {
        check(from, "![a\\\nb](/o)\n", "![a\nb](/o)\n", &[]);
        check(from, "![a *b\nc*](/o)\n", "![a b\nc](/o)\n", &[]);
    }
    let reference = "![a\nb][r]\n\n[r]: /o\n";
    check(Gfm, reference, reference, &[]);
}

#[test]
fn html_gives_an_ordinary_paragraph() {
    for (input, source) in [
        (
            "<p>a</p><p><img src=\"/o\" alt=\"a\nb\"></p>",
            "a\n\n![a\nb](/o)\n",
        ),
        (
            "<img src=\"/o\" alt=\"a\nb\"><img src=\"/p\" alt=\"c\">",
            "![a\nb](/o)\n\n![c](/p)\n",
        ),
        (
            "<p class=\"c\"><img src=\"/o\" alt=\"a\nb\"></p>",
            "{.c}\n![a\nb](/o)\n",
        ),
        (
            "<figure class=\"w\"><img src=\"/o\" alt=\"a\nb\" class=\"k\"></figure>",
            "{.w}\n![a\nb](/o){.k}\n",
        ),
    ] {
        html(input, source, &[]);
    }
    // A shortcut form that is written in full is no block image either.
    html(
        "<p><img src=\"/o\" alt=\"x\n%% y\" data-carve-ref=\"r\" data-carve-ref-shortcut></p>",
        "![x\n%% y][r]\n\n[r]: /o\n",
        &["import-carrier-ignored"],
    );
    html(
        "<p><img src=\"/o\" alt=\"x\ny\" data-carve-ref=\"a]b\" data-carve-ref-shortcut></p>",
        "![x\ny](/o)\n",
        &["import-carrier-ignored"],
    );
}

#[test]
fn the_lines_of_an_alt_text_are_read_as_a_parse_reads_them() {
    for alt in ["a\n   b", "a \t\n\tb", "a\n\n \nb", "a&#13;\nb"] {
        let input = format!("<p><img src=\"/o\" alt=\"{alt}\"></p>");
        html(&input, "![a\nb](/o)\n", &[HINT]);
    }
}

#[test]
fn a_caption_and_a_cell_join_the_lines() {
    html(
        "<figure><img src=\"/o\" alt=\"a\n  b\"><figcaption>C</figcaption></figure>",
        "![a b](/o)\n^ C\n",
        &[HINT, HINT],
    );
    html(
        "<table><tr><th>h</th></tr><tr><td><em><img src=\"/o\" alt=\"a\nb\"></em></td></tr></table>",
        "|= h |\n| /![a b](/o)/ |\n",
        &[HINT],
    );
}
