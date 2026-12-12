//! Complete fmt, HTML and AST pins for preserved 0.1.14 line comments.
use carve::api::{self, Carve, FormatOptions, ParseOptions};
use carve::{RenderOptions, render};

fn check(
    source: &str,
    expected_fmt: &str,
    expected_html: &str,
    expected_tree: &str,
    expected_fmt_tree: &str,
) {
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("format");
    assert_eq!(formatted, expected_fmt);
    assert_eq!(render(source, &RenderOptions::default()), expected_html);
    assert_eq!(render(&formatted, &RenderOptions::default()), expected_html);
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    let fmt_tree = api::parse(&formatted, &ParseOptions::default()).expect("parse fmt");
    assert_eq!(api::encode_tree(&tree), expected_tree);
    assert_eq!(api::encode_tree(&fmt_tree), expected_fmt_tree);
}

// line comment in div trims trailing space: same comment content before and after fmt.
#[test]
fn compat01_comment_0() {
    check(
        ":::\n%%. \n",
        ":::\n%% .\n:::\n",
        "<div>\n\n</div>",
        r########"{"astVersion":"3.0","children":[{"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":8,"startColumn":1,"startLine":2,"startOffset":4},"type":"comment","value":"."}],"pos":{"endColumn":5,"endLine":2,"endOffset":8,"startColumn":1,"startLine":1,"startOffset":0},"type":"div"}],"srcByteLength":9,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":8,"startColumn":1,"startLine":2,"startOffset":4},"type":"comment","value":"."}],"pos":{"endColumn":4,"endLine":3,"endOffset":12,"startColumn":1,"startLine":1,"startOffset":0},"type":"div"}],"srcByteLength":13,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// line comment in div trims trailing space and tab: same comment content before and after fmt.
#[test]
fn compat01_comment_1() {
    check(
        ":::\n%%. \t\n",
        ":::\n%% .\n:::\n",
        "<div>\n\n</div>",
        r########"{"astVersion":"3.0","children":[{"children":[{"form":"line","pos":{"endColumn":6,"endLine":2,"endOffset":9,"startColumn":1,"startLine":2,"startOffset":4},"type":"comment","value":"."}],"pos":{"endColumn":6,"endLine":2,"endOffset":9,"startColumn":1,"startLine":1,"startOffset":0},"type":"div"}],"srcByteLength":10,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":8,"startColumn":1,"startLine":2,"startOffset":4},"type":"comment","value":"."}],"pos":{"endColumn":4,"endLine":3,"endOffset":12,"startColumn":1,"startLine":1,"startOffset":0},"type":"div"}],"srcByteLength":13,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// line comment in div trims trailing tab: same comment content before and after fmt.
#[test]
fn compat01_comment_2() {
    check(
        ":::\n%%.\t\n",
        ":::\n%% .\n:::\n",
        "<div>\n\n</div>",
        r########"{"astVersion":"3.0","children":[{"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":8,"startColumn":1,"startLine":2,"startOffset":4},"type":"comment","value":"."}],"pos":{"endColumn":5,"endLine":2,"endOffset":8,"startColumn":1,"startLine":1,"startOffset":0},"type":"div"}],"srcByteLength":9,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":8,"startColumn":1,"startLine":2,"startOffset":4},"type":"comment","value":"."}],"pos":{"endColumn":4,"endLine":3,"endOffset":12,"startColumn":1,"startLine":1,"startOffset":0},"type":"div"}],"srcByteLength":13,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// two spaces then x: same comment content before and after fmt.
#[test]
fn compat01_comment_3() {
    check(
        "%%  x \t\n",
        "%%  x\n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":8,"endLine":1,"endOffset":7,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":" x"}],"srcByteLength":8,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":" x"}],"srcByteLength":6,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// space x CRLF: same comment content before and after fmt.
#[test]
fn compat01_comment_4() {
    check(
        "%% x \r\n",
        "%% x\n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"x"}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"x"}],"srcByteLength":5,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// inline two spaces then y: same comment content before and after fmt.
#[test]
fn compat01_comment_5() {
    check(
        "x %%  y \t\n",
        "x %%  y\n",
        "<p>x</p>",
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"x"},{"form":"line","pos":{"endColumn":10,"endLine":1,"endOffset":9,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":" y"}],"pos":{"endColumn":10,"endLine":1,"endOffset":9,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":10,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"x"},{"form":"line","pos":{"endColumn":8,"endLine":1,"endOffset":7,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":" y"}],"pos":{"endColumn":8,"endLine":1,"endOffset":7,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":8,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// nonbreaking space: same comment content before and after fmt.
#[test]
fn compat01_comment_6() {
    check(
        "%%  \n",
        "%%  \n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":5,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":" "}],"srcByteLength":6,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":5,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":" "}],"srcByteLength":6,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// vertical tab before x: same comment content before and after fmt.
#[test]
fn compat01_comment_7() {
    check(
        "%%\u{000b}x\n",
        "%% \u{000b}x\n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"\u000bx"}],"srcByteLength":5,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"\u000bx"}],"srcByteLength":6,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// vertical tab and space before x: same comment content before and after fmt.
#[test]
fn compat01_comment_8() {
    check(
        "%%\u{000b} x\n",
        "%% \u{000b} x\n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"\u000b x"}],"srcByteLength":6,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":7,"endLine":1,"endOffset":6,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"\u000b x"}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// two tabs before x: same comment content before and after fmt.
#[test]
fn compat01_comment_9() {
    check(
        "%%\t\tx\t\n",
        "%% \t\tx\n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":7,"endLine":1,"endOffset":6,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"\t\tx"}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":7,"endLine":1,"endOffset":6,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"\t\tx"}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// inline two tabs before x: same comment content before and after fmt.
#[test]
fn compat01_comment_10() {
    check(
        "z %%\t\tx\t\n",
        "z %% \t\tx\n",
        "<p>z</p>",
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"z"},{"form":"line","pos":{"endColumn":9,"endLine":1,"endOffset":8,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":"\t\tx"}],"pos":{"endColumn":9,"endLine":1,"endOffset":8,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":9,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"z"},{"form":"line","pos":{"endColumn":9,"endLine":1,"endOffset":8,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":"\t\tx"}],"pos":{"endColumn":9,"endLine":1,"endOffset":8,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":9,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// tab then nonbreaking space: same comment content before and after fmt.
#[test]
fn compat01_comment_11() {
    check(
        "%%\t \n",
        "%% \t \n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":5,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"\t "}],"srcByteLength":6,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":6,"endLine":1,"endOffset":6,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"\t "}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// two spaces separator at top level: same comment content before and after fmt.
#[test]
fn compat01_comment_12() {
    check(
        "%%  x",
        "%%  x\n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":" x"}],"srcByteLength":5,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":" x"}],"srcByteLength":6,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// two spaces separator at after z: same comment content before and after fmt.
#[test]
fn compat01_comment_13() {
    check(
        "z %%  x",
        "z %%  x\n",
        "<p>z</p>",
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"z"},{"form":"line","pos":{"endColumn":8,"endLine":1,"endOffset":7,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":" x"}],"pos":{"endColumn":8,"endLine":1,"endOffset":7,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"z"},{"form":"line","pos":{"endColumn":8,"endLine":1,"endOffset":7,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":" x"}],"pos":{"endColumn":8,"endLine":1,"endOffset":7,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":8,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// tab and space separator at top level: same comment content before and after fmt.
#[test]
fn compat01_comment_14() {
    check(
        "%%\t x",
        "%% \t x\n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"\t x"}],"srcByteLength":5,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":7,"endLine":1,"endOffset":6,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"\t x"}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// tab and space separator at after z: same comment content before and after fmt.
#[test]
fn compat01_comment_15() {
    check(
        "z %%\t x",
        "z %% \t x\n",
        "<p>z</p>",
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"z"},{"form":"line","pos":{"endColumn":8,"endLine":1,"endOffset":7,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":"\t x"}],"pos":{"endColumn":8,"endLine":1,"endOffset":7,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"z"},{"form":"line","pos":{"endColumn":9,"endLine":1,"endOffset":8,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":"\t x"}],"pos":{"endColumn":9,"endLine":1,"endOffset":8,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":9,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// none separator at top level: same comment content before and after fmt.
#[test]
fn compat01_comment_16() {
    check(
        "%%x",
        "%% x\n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"x"}],"srcByteLength":3,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":"x"}],"srcByteLength":5,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// none separator at after z: same comment content before and after fmt.
#[test]
fn compat01_comment_17() {
    check(
        "z %%x",
        "z %% x\n",
        "<p>z</p>",
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"z"},{"form":"line","pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":"x"}],"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":5,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"z"},{"form":"line","pos":{"endColumn":7,"endLine":1,"endOffset":6,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":"x"}],"pos":{"endColumn":7,"endLine":1,"endOffset":6,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// nonbreaking space separator at top level: same comment content before and after fmt.
#[test]
fn compat01_comment_18() {
    check(
        "%% x",
        "%%  x\n",
        "",
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":5,"endLine":1,"endOffset":5,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":" x"}],"srcByteLength":5,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"form":"line","pos":{"endColumn":6,"endLine":1,"endOffset":6,"startColumn":1,"startLine":1,"startOffset":0},"type":"comment","value":" x"}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// nonbreaking space separator at after z: same comment content before and after fmt.
#[test]
fn compat01_comment_19() {
    check(
        "z %% x",
        "z %%  x\n",
        "<p>z</p>",
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"z"},{"form":"line","pos":{"endColumn":7,"endLine":1,"endOffset":7,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":" x"}],"pos":{"endColumn":7,"endLine":1,"endOffset":7,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":7,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
        r########"{"astVersion":"3.0","children":[{"children":[{"pos":{"endColumn":2,"endLine":1,"endOffset":1,"startColumn":1,"startLine":1,"startOffset":0},"type":"text","value":"z"},{"form":"line","pos":{"endColumn":8,"endLine":1,"endOffset":8,"startColumn":2,"startLine":1,"startOffset":1},"type":"comment","value":" x"}],"pos":{"endColumn":8,"endLine":1,"endOffset":8,"startColumn":1,"startLine":1,"startOffset":0},"type":"paragraph"}],"srcByteLength":9,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}
