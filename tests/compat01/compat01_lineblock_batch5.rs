//! Complete HTML, writer, and AST pins for preserved line-block comments.
use carve::api::{self, Carve, FormatOptions, ParseOptions};
use carve::{RenderOptions, render};

// Tagged 0.1.14 line-block row 0: exact output target.
#[test]
fn compat01_lineblock_0() {
    let source = "::: |\n%%%\nsecret\n%%%\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n\n</div>"
    );
}

// Tagged 0.1.14 line-block row 1: exact output target.
#[test]
fn compat01_lineblock_1() {
    let source = "::: |\na\n%%%\none\n\ntwo\n%%%\nc\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>a<br>\nc</p>\n</div>"
    );
}

// Tagged 0.1.14 line-block row 2: exact output target.
#[test]
fn compat01_lineblock_2() {
    let source = "::: |\na\n%%%% t\nx\n  %%%%\nc\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>a<br>\nc</p>\n</div>"
    );
}

// Tagged 0.1.14 line-block row 3: exact output target.
#[test]
fn compat01_lineblock_3() {
    let source = "::: |\na\n%%%\nc\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>a</p>\n</div>"
    );
}

// Tagged 0.1.14 line-block row 4: exact output target.
#[test]
fn compat01_lineblock_4() {
    let source = "::: |\n %%%\nx\n%%%\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n\n</div>"
    );
}

// Tagged 0.1.14 line-block row 5: exact output target.
#[test]
fn compat01_lineblock_5() {
    let source = "::: |\na\n\n%%%\nx\n%%%\n\nb\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>a</p>\n  <p>b</p>\n</div>"
    );
}

// Tagged 0.1.14 line-block row 6: exact output target.
#[test]
fn compat01_lineblock_6() {
    let source = "::: |\n%%%\nsecret\n%%%\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n\n</div>"
    );
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("fmt");
    assert_eq!(formatted, "::: |\n%%%\nsecret\n%%%\n:::\n");
}

// Tagged 0.1.14 line-block row 7: exact output target.
#[test]
fn compat01_lineblock_7() {
    let source = "::: |\na\n%%%\none\n\ntwo\n%%%\nc\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>a<br>\nc</p>\n</div>"
    );
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("fmt");
    assert_eq!(formatted, "::: |\na\n%%%\none\n\ntwo\n%%%\nc\n:::\n");
}

// Tagged 0.1.14 line-block row 8: exact output target.
#[test]
fn compat01_lineblock_8() {
    let source = "::: |\n%%%\nx\n%%%\nc\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>c</p>\n</div>"
    );
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("fmt");
    assert_eq!(formatted, "::: |\n%%%\nx\n%%%\nc\n:::\n");
}

// Tagged 0.1.14 line-block row 9: exact output target.
#[test]
fn compat01_lineblock_9() {
    let source = "::: |\na\\\n%%%\nx\n%%%\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>a<br>\n</p>\n</div>"
    );
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("fmt");
    assert_eq!(formatted, "::: |\na\\\n%%%\nx\n%%%\n:::\n");
}

// Tagged 0.1.14 line-block row 10: exact output target.
#[test]
fn compat01_lineblock_10() {
    let source = "> ::: |\n> a\\\n> %%%\n> x\n> %%%\n> :::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<blockquote>\n  <div class=\"line-block\">\n    <p>a<br>\n</p>\n  </div>\n</blockquote>"
    );
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("fmt");
    assert_eq!(formatted, "> ::: |\n> a\\\n> %%%\n> x\n> %%%\n> :::\n");
}

// Tagged 0.1.14 line-block row 11: exact output target.
#[test]
fn compat01_lineblock_11() {
    let source = "::: |\n*a\n%%%\nx\n%%%\nb*\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>*a<br>\nb*</p>\n</div>"
    );
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("fmt");
    assert_eq!(formatted, "::: |\n*a\n%%%\nx\n%%%\nb*\n:::\n");
}

// Tagged 0.1.14 line-block row 12: exact output target.
#[test]
fn compat01_lineblock_12() {
    let source = "::: |\n%%% t\n%%%%\n  %%%%\na\n:::\n";
    assert_eq!(
        render(source, &RenderOptions::default()),
        "<div class=\"line-block\">\n\n</div>"
    );
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("fmt");
    assert_eq!(formatted, "::: |\n%%%\nt\n%%%\n%%%\na\n%%%\n:::\n");
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    let written_tree = api::parse(&formatted, &ParseOptions::default()).expect("parse fmt");
    assert_eq!(
        api::encode_tree(&tree),
        r#"{"astVersion":"3.0","children":[{"children":[{"form":"block","pos":{"endColumn":5,"endLine":3,"endOffset":16,"startColumn":1,"startLine":2,"startOffset":6},"type":"comment","value":"t"},{"form":"block","pos":{"endColumn":2,"endLine":5,"endOffset":25,"startColumn":3,"startLine":4,"startOffset":19},"type":"comment","value":"a"}],"pos":{"endColumn":4,"endLine":6,"endOffset":29,"startColumn":1,"startLine":1,"startOffset":0},"type":"line_block"}],"srcByteLength":30,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#
    );
    assert_eq!(
        api::encode_tree(&written_tree),
        r#"{"astVersion":"3.0","children":[{"children":[{"form":"block","pos":{"endColumn":4,"endLine":4,"endOffset":15,"startColumn":1,"startLine":2,"startOffset":6},"type":"comment","value":"t"},{"form":"block","pos":{"endColumn":4,"endLine":7,"endOffset":25,"startColumn":1,"startLine":5,"startOffset":16},"type":"comment","value":"a"}],"pos":{"endColumn":4,"endLine":8,"endOffset":29,"startColumn":1,"startLine":1,"startOffset":0},"type":"line_block"}],"srcByteLength":30,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#
    );
}
