//! Complete HTML pins for preserved comment-contained definition assertions.
use carve::{RenderOptions, render};

fn check(source: &str, expected: &str) {
    assert_eq!(render(source, &RenderOptions::default()), expected);
}

// 0.1.14 assertion 0: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_0() {
    check(
        "- a\n+\n%%%\n[r]: /u\n*[HTML]: Hyper\n%%%\n\nSee [r][] and HTML.\n",
        "<ul>\n  <li>a</li>\n</ul>\n<p>See [r][] and HTML.</p>",
    );
}

// 0.1.14 assertion 1: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_1() {
    check(
        "- a\n+\n%%%%\n[r]: /u\n*[HTML]: Hyper\n%%%%\n\nSee [r][] and HTML.\n",
        "<ul>\n  <li>a</li>\n</ul>\n<p>See [r][] and HTML.</p>",
    );
}

// 0.1.14 assertion 2: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_2() {
    check(
        "1. a\n+\n%%%\n[r]: /u\n*[HTML]: Hyper\n%%%\n\nSee [r][] and HTML.\n",
        "<ol>\n  <li>a</li>\n</ol>\n<p>See [r][] and HTML.</p>",
    );
}

// 0.1.14 assertion 3: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_3() {
    check(
        "1. a\n+\n%%%%\n[r]: /u\n*[HTML]: Hyper\n%%%%\n\nSee [r][] and HTML.\n",
        "<ol>\n  <li>a</li>\n</ol>\n<p>See [r][] and HTML.</p>",
    );
}

// 0.1.14 assertion 4: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_4() {
    check(
        "> a\n+\n%%%\n[r]: /u\n*[HTML]: Hyper\n%%%\n\nSee [r][] and HTML.\n",
        "<blockquote><p>a</p></blockquote>\n<p>See [r][] and HTML.</p>",
    );
}

// 0.1.14 assertion 5: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_5() {
    check(
        "> a\n+\n%%%%\n[r]: /u\n*[HTML]: Hyper\n%%%%\n\nSee [r][] and HTML.\n",
        "<blockquote><p>a</p></blockquote>\n<p>See [r][] and HTML.</p>",
    );
}

// 0.1.14 assertion 6: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_6() {
    check(
        "- a\n  - b\n+\n%%%\n[r]: /u\n*[HTML]: Hyper\n%%%\n\nSee [r][] and HTML.\n",
        "<ul>\n  <li>a\n    <ul>\n      <li>b</li>\n    </ul>\n  </li>\n</ul>\n<p>See [r][] and HTML.</p>",
    );
}

// 0.1.14 assertion 7: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_7() {
    check(
        "- a\n  - b\n+\n%%%%\n[r]: /u\n*[HTML]: Hyper\n%%%%\n\nSee [r][] and HTML.\n",
        "<ul>\n  <li>a\n    <ul>\n      <li>b</li>\n    </ul>\n  </li>\n</ul>\n<p>See [r][] and HTML.</p>",
    );
}

// 0.1.14 assertion 8: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_8() {
    check(
        "See[^n].\n\n[^n]: x\n%%%\n[r]: /u\n%%%\n\nSee [r][] and HTML.\n",
        "<p>See<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>.</p>\n<p>See [r][] and HTML.</p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>x<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>",
    );
}

// 0.1.14 assertion 9: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_9() {
    check(
        "See[^n].\n\n[^n]: x\n %%%\n [r]: /u\n %%%\n\nSee [r][] and HTML.\n",
        "<p>See<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>.</p>\n<p>See [r][] and HTML.</p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>x<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>",
    );
}

// 0.1.14 assertion 10: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_10() {
    check(
        "See[^n].\n\n[^n]: x\n  %%%\n  [r]: /u\n  %%%\n\nSee [r][] and HTML.\n",
        "<p>See<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>.</p>\n<p>See [r][] and HTML.</p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>x<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>",
    );
}

// 0.1.14 assertion 11: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_11() {
    check(
        "See[^n].\n\n[^n]: x\n    %%%\n    [r]: /u\n    %%%\n\nSee [r][] and HTML.\n",
        "<p>See<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>.</p>\n<p>See [r][] and HTML.</p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>x<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>",
    );
}

// 0.1.14 assertion 12: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_12() {
    check(
        "See[^n].\n\n[^n]: x\n\n%%%\n[r]: /u\n%%%\n\nSee [r][] and HTML.\n",
        "<p>See<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>.</p>\n<p>See [r][] and HTML.</p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>x<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>",
    );
}

// 0.1.14 assertion 13: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_13() {
    check(
        "See[^n].\n\n[^n]: x\n\n %%%\n [r]: /u\n %%%\n\nSee [r][] and HTML.\n",
        "<p>See<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>.</p>\n<p>See [r][] and HTML.</p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>x<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>",
    );
}

// 0.1.14 assertion 14: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_14() {
    check(
        "See[^n].\n\n[^n]: x\n\n  %%%\n  [r]: /u\n  %%%\n\nSee [r][] and HTML.\n",
        "<p>See<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>.</p>\n<p>See [r][] and HTML.</p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>x<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>",
    );
}

// 0.1.14 assertion 15: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_15() {
    check(
        "See[^n].\n\n[^n]: x\n\n    %%%\n    [r]: /u\n    %%%\n\nSee [r][] and HTML.\n",
        "<p>See<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>.</p>\n<p>See [r][] and HTML.</p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>x<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>",
    );
}

// 0.1.14 assertion ticket: definitions inside a comment do not register.
#[test]
fn compat01_comment_definition_ticket() {
    check(
        "- a\n+\n%%%\n[r]: /u\n%%%\n\nSee [r][].\n",
        "<ul>\n  <li>a</li>\n</ul>\n<p>See [r][].</p>",
    );
}
