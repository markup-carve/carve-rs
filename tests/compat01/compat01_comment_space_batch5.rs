//! Complete HTML and writer pins for inline comment spacing.
use carve::api::{Carve, FormatOptions};
use carve::{RenderOptions, render};

fn check(source: &str, expected_html: &str, expected_fmt: &str) {
    let formatter = Carve::new();
    let fmt = formatter
        .format(source, &FormatOptions::default())
        .expect("fmt");
    assert_eq!(render(source, &RenderOptions::default()), expected_html);
    assert_eq!(fmt, expected_fmt);
    assert_eq!(render(&fmt, &RenderOptions::default()), expected_html);
    assert_eq!(
        formatter
            .format(&fmt, &FormatOptions::default())
            .expect("refmt"),
        fmt
    );
}

// Tagged 0.1.14 inline-comment row 0: exact HTML and formatted source.
#[test]
fn compat01_comment_space_0() {
    check("{,y,} %% c\n", "<p><sub>y</sub></p>", "{,y,} %% c\n");
}

// Tagged 0.1.14 inline-comment row 1: exact HTML and formatted source.
#[test]
fn compat01_comment_space_1() {
    check("{^x^} %% c\n", "<p><sup>x</sup></p>", "{^x^} %% c\n");
}

// Tagged 0.1.14 inline-comment row 2: exact HTML and formatted source.
#[test]
fn compat01_comment_space_2() {
    check("=h= %% c\n", "<p>=h=</p>", "\\=h= %% c\n");
}

// Tagged 0.1.14 inline-comment row 3: exact HTML and formatted source.
#[test]
fn compat01_comment_space_3() {
    check("/i/ %% c\n", "<p><em>i</em></p>", "/i/ %% c\n");
}

// Tagged 0.1.14 inline-comment row 4: exact HTML and formatted source.
#[test]
fn compat01_comment_space_4() {
    check("*b* %% c\n", "<p><strong>b</strong></p>", "*b* %% c\n");
}

// Tagged 0.1.14 inline-comment row 5: exact HTML and formatted source.
#[test]
fn compat01_comment_space_5() {
    check(
        "[t](u) %% c\n",
        "<p><a href=\"u\">t</a></p>",
        "[t](u) %% c\n",
    );
}

// Tagged 0.1.14 inline-comment row 6: exact HTML and formatted source.
#[test]
fn compat01_comment_space_6() {
    check(
        "![a](/u) %% c\n",
        "<p><img src=\"/u\" alt=\"a\"></p>",
        "![a](/u) %% c\n",
    );
}

// Tagged 0.1.14 inline-comment row 7: exact HTML and formatted source.
#[test]
fn compat01_comment_space_7() {
    check("$m$ %% c\n", "<p>$m$</p>", "$m$ %% c\n");
}

// Tagged 0.1.14 inline-comment row 8: exact HTML and formatted source.
#[test]
fn compat01_comment_space_8() {
    check("{,y,}%% c\n", "<p><sub>y</sub>%% c</p>", "{,y,}%% c\n");
}

// Tagged 0.1.14 inline-comment row 9: exact HTML and formatted source.
#[test]
fn compat01_comment_space_9() {
    check("%% c\n", "", "%% c\n");
}

// Tagged 0.1.14 inline-comment row 10: exact HTML and formatted source.
#[test]
fn compat01_comment_space_10() {
    check(
        "::: note\n%% c\n:::\n",
        "<aside class=\"admonition note\" aria-label=\"Note\">\n\n</aside>",
        "::: note\n%% c\n:::\n",
    );
}

// Tagged 0.1.14 inline-comment row 11: exact HTML and formatted source.
#[test]
fn compat01_comment_space_11() {
    check("word %% c\n", "<p>word</p>", "word %% c\n");
}
