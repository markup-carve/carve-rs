//! Complete HTML and AST pins for preserved below-column comment assertions.
use carve::api::{self, ParseOptions};
use carve::{RenderOptions, render};

fn check(source: &str, expected_html: &str, expected_tree: &str) {
    assert_eq!(render(source, &RenderOptions::default()), expected_html);
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    assert_eq!(api::encode_tree(&tree), expected_tree);
}

// quote depth 0, named three-colon div, indented line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_0() {
    check(
        "- ::: inner\n %% c\n text\n",
        "<ul>\n  <li>\n    <div class=\"inner\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":6,"endLine":2,"endOffset":17,"startColumn":2,"startLine":2,"startOffset":13},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":6,"endLine":3,"endOffset":23,"startColumn":2,"startLine":3,"startOffset":19},"type":"text","value":"text"}],"pos":{"endColumn":6,"endLine":3,"endOffset":23,"startColumn":2,"startLine":3,"startOffset":19},"type":"paragraph"}],"pos":{"endColumn":6,"endLine":3,"endOffset":23,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":6,"endLine":3,"endOffset":23,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":6,"endLine":3,"endOffset":23,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":24,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named three-colon div, indented line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_1() {
    check(
        "- ::: inner\n %% c\n  text\n",
        "<ul>\n  <li>\n    <div class=\"inner\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":6,"endLine":2,"endOffset":17,"startColumn":2,"startLine":2,"startOffset":13},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":7,"endLine":3,"endOffset":24,"startColumn":3,"startLine":3,"startOffset":20},"type":"text","value":"text"}],"pos":{"endColumn":7,"endLine":3,"endOffset":24,"startColumn":3,"startLine":3,"startOffset":20},"type":"paragraph"}],"pos":{"endColumn":7,"endLine":3,"endOffset":24,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":7,"endLine":3,"endOffset":24,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":7,"endLine":3,"endOffset":24,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":25,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named three-colon div, column-zero line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_2() {
    check(
        "- ::: inner\n%% c\n text\n",
        "<ul>\n  <li>\n    <div class=\"inner\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":16,"startColumn":1,"startLine":2,"startOffset":12},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":6,"endLine":3,"endOffset":22,"startColumn":2,"startLine":3,"startOffset":18},"type":"text","value":"text"}],"pos":{"endColumn":6,"endLine":3,"endOffset":22,"startColumn":2,"startLine":3,"startOffset":18},"type":"paragraph"}],"pos":{"endColumn":6,"endLine":3,"endOffset":22,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":6,"endLine":3,"endOffset":22,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":6,"endLine":3,"endOffset":22,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":23,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named three-colon div, column-zero line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_3() {
    check(
        "- ::: inner\n%% c\n  text\n",
        "<ul>\n  <li>\n    <div class=\"inner\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":16,"startColumn":1,"startLine":2,"startOffset":12},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":7,"endLine":3,"endOffset":23,"startColumn":3,"startLine":3,"startOffset":19},"type":"text","value":"text"}],"pos":{"endColumn":7,"endLine":3,"endOffset":23,"startColumn":3,"startLine":3,"startOffset":19},"type":"paragraph"}],"pos":{"endColumn":7,"endLine":3,"endOffset":23,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":7,"endLine":3,"endOffset":23,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":7,"endLine":3,"endOffset":23,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":24,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named three-colon div, three-line comment block, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_4() {
    check(
        "- ::: inner\n %%%\n hidden\n %%%\n text\n",
        "<ul>\n  <li>\n    <div class=\"inner\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"block","pos":{"endColumn":5,"endLine":4,"endOffset":29,"startColumn":2,"startLine":2,"startOffset":13},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":6,"endLine":5,"endOffset":35,"startColumn":2,"startLine":5,"startOffset":31},"type":"text","value":"text"}],"pos":{"endColumn":6,"endLine":5,"endOffset":35,"startColumn":2,"startLine":5,"startOffset":31},"type":"paragraph"}],"pos":{"endColumn":6,"endLine":5,"endOffset":35,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":6,"endLine":5,"endOffset":35,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":6,"endLine":5,"endOffset":35,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":36,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named three-colon div, three-line comment block, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_5() {
    check(
        "- ::: inner\n %%%\n hidden\n %%%\n  text\n",
        "<ul>\n  <li>\n    <div class=\"inner\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"block","pos":{"endColumn":5,"endLine":4,"endOffset":29,"startColumn":2,"startLine":2,"startOffset":13},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":7,"endLine":5,"endOffset":36,"startColumn":3,"startLine":5,"startOffset":32},"type":"text","value":"text"}],"pos":{"endColumn":7,"endLine":5,"endOffset":36,"startColumn":3,"startLine":5,"startOffset":32},"type":"paragraph"}],"pos":{"endColumn":7,"endLine":5,"endOffset":36,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":7,"endLine":5,"endOffset":36,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":7,"endLine":5,"endOffset":36,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":37,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, anonymous three-colon div, indented line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_6() {
    check(
        "- :::\n %% c\n text\n",
        "<ul>\n  <li>\n    <div>\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":6,"endLine":2,"endOffset":11,"startColumn":2,"startLine":2,"startOffset":7},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":6,"endLine":3,"endOffset":17,"startColumn":2,"startLine":3,"startOffset":13},"type":"text","value":"text"}],"pos":{"endColumn":6,"endLine":3,"endOffset":17,"startColumn":2,"startLine":3,"startOffset":13},"type":"paragraph"}],"pos":{"endColumn":6,"endLine":3,"endOffset":17,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":6,"endLine":3,"endOffset":17,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":6,"endLine":3,"endOffset":17,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":18,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, anonymous three-colon div, indented line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_7() {
    check(
        "- :::\n %% c\n  text\n",
        "<ul>\n  <li>\n    <div>\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":6,"endLine":2,"endOffset":11,"startColumn":2,"startLine":2,"startOffset":7},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":7,"endLine":3,"endOffset":18,"startColumn":3,"startLine":3,"startOffset":14},"type":"text","value":"text"}],"pos":{"endColumn":7,"endLine":3,"endOffset":18,"startColumn":3,"startLine":3,"startOffset":14},"type":"paragraph"}],"pos":{"endColumn":7,"endLine":3,"endOffset":18,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":7,"endLine":3,"endOffset":18,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":7,"endLine":3,"endOffset":18,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":19,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, anonymous three-colon div, column-zero line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_8() {
    check(
        "- :::\n%% c\n text\n",
        "<ul>\n  <li>\n    <div>\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":10,"startColumn":1,"startLine":2,"startOffset":6},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":6,"endLine":3,"endOffset":16,"startColumn":2,"startLine":3,"startOffset":12},"type":"text","value":"text"}],"pos":{"endColumn":6,"endLine":3,"endOffset":16,"startColumn":2,"startLine":3,"startOffset":12},"type":"paragraph"}],"pos":{"endColumn":6,"endLine":3,"endOffset":16,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":6,"endLine":3,"endOffset":16,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":6,"endLine":3,"endOffset":16,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":17,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, anonymous three-colon div, column-zero line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_9() {
    check(
        "- :::\n%% c\n  text\n",
        "<ul>\n  <li>\n    <div>\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":10,"startColumn":1,"startLine":2,"startOffset":6},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":7,"endLine":3,"endOffset":17,"startColumn":3,"startLine":3,"startOffset":13},"type":"text","value":"text"}],"pos":{"endColumn":7,"endLine":3,"endOffset":17,"startColumn":3,"startLine":3,"startOffset":13},"type":"paragraph"}],"pos":{"endColumn":7,"endLine":3,"endOffset":17,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":7,"endLine":3,"endOffset":17,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":7,"endLine":3,"endOffset":17,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":18,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, anonymous three-colon div, three-line comment block, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_10() {
    check(
        "- :::\n %%%\n hidden\n %%%\n text\n",
        "<ul>\n  <li>\n    <div>\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"form":"block","pos":{"endColumn":5,"endLine":4,"endOffset":23,"startColumn":2,"startLine":2,"startOffset":7},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":6,"endLine":5,"endOffset":29,"startColumn":2,"startLine":5,"startOffset":25},"type":"text","value":"text"}],"pos":{"endColumn":6,"endLine":5,"endOffset":29,"startColumn":2,"startLine":5,"startOffset":25},"type":"paragraph"}],"pos":{"endColumn":6,"endLine":5,"endOffset":29,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":6,"endLine":5,"endOffset":29,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":6,"endLine":5,"endOffset":29,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":30,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, anonymous three-colon div, three-line comment block, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_11() {
    check(
        "- :::\n %%%\n hidden\n %%%\n  text\n",
        "<ul>\n  <li>\n    <div>\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"form":"block","pos":{"endColumn":5,"endLine":4,"endOffset":23,"startColumn":2,"startLine":2,"startOffset":7},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":7,"endLine":5,"endOffset":30,"startColumn":3,"startLine":5,"startOffset":26},"type":"text","value":"text"}],"pos":{"endColumn":7,"endLine":5,"endOffset":30,"startColumn":3,"startLine":5,"startOffset":26},"type":"paragraph"}],"pos":{"endColumn":7,"endLine":5,"endOffset":30,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":7,"endLine":5,"endOffset":30,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":7,"endLine":5,"endOffset":30,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":31,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named four-colon div, indented line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_12() {
    check(
        "- :::: w\n %% c\n text\n",
        "<ul>\n  <li>\n    <div class=\"w\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":6,"endLine":2,"endOffset":14,"startColumn":2,"startLine":2,"startOffset":10},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":6,"endLine":3,"endOffset":20,"startColumn":2,"startLine":3,"startOffset":16},"type":"text","value":"text"}],"pos":{"endColumn":6,"endLine":3,"endOffset":20,"startColumn":2,"startLine":3,"startOffset":16},"type":"paragraph"}],"pos":{"endColumn":6,"endLine":3,"endOffset":20,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":6,"endLine":3,"endOffset":20,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":6,"endLine":3,"endOffset":20,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":21,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named four-colon div, indented line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_13() {
    check(
        "- :::: w\n %% c\n  text\n",
        "<ul>\n  <li>\n    <div class=\"w\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":6,"endLine":2,"endOffset":14,"startColumn":2,"startLine":2,"startOffset":10},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":7,"endLine":3,"endOffset":21,"startColumn":3,"startLine":3,"startOffset":17},"type":"text","value":"text"}],"pos":{"endColumn":7,"endLine":3,"endOffset":21,"startColumn":3,"startLine":3,"startOffset":17},"type":"paragraph"}],"pos":{"endColumn":7,"endLine":3,"endOffset":21,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":7,"endLine":3,"endOffset":21,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":7,"endLine":3,"endOffset":21,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":22,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named four-colon div, column-zero line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_14() {
    check(
        "- :::: w\n%% c\n text\n",
        "<ul>\n  <li>\n    <div class=\"w\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":13,"startColumn":1,"startLine":2,"startOffset":9},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":6,"endLine":3,"endOffset":19,"startColumn":2,"startLine":3,"startOffset":15},"type":"text","value":"text"}],"pos":{"endColumn":6,"endLine":3,"endOffset":19,"startColumn":2,"startLine":3,"startOffset":15},"type":"paragraph"}],"pos":{"endColumn":6,"endLine":3,"endOffset":19,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":6,"endLine":3,"endOffset":19,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":6,"endLine":3,"endOffset":19,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":20,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named four-colon div, column-zero line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_15() {
    check(
        "- :::: w\n%% c\n  text\n",
        "<ul>\n  <li>\n    <div class=\"w\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":5,"endLine":2,"endOffset":13,"startColumn":1,"startLine":2,"startOffset":9},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":7,"endLine":3,"endOffset":20,"startColumn":3,"startLine":3,"startOffset":16},"type":"text","value":"text"}],"pos":{"endColumn":7,"endLine":3,"endOffset":20,"startColumn":3,"startLine":3,"startOffset":16},"type":"paragraph"}],"pos":{"endColumn":7,"endLine":3,"endOffset":20,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":7,"endLine":3,"endOffset":20,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":7,"endLine":3,"endOffset":20,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":21,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named four-colon div, three-line comment block, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_16() {
    check(
        "- :::: w\n %%%\n hidden\n %%%\n text\n",
        "<ul>\n  <li>\n    <div class=\"w\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"block","pos":{"endColumn":5,"endLine":4,"endOffset":26,"startColumn":2,"startLine":2,"startOffset":10},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":6,"endLine":5,"endOffset":32,"startColumn":2,"startLine":5,"startOffset":28},"type":"text","value":"text"}],"pos":{"endColumn":6,"endLine":5,"endOffset":32,"startColumn":2,"startLine":5,"startOffset":28},"type":"paragraph"}],"pos":{"endColumn":6,"endLine":5,"endOffset":32,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":6,"endLine":5,"endOffset":32,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":6,"endLine":5,"endOffset":32,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":33,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 0, named four-colon div, three-line comment block, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_17() {
    check(
        "- :::: w\n %%%\n hidden\n %%%\n  text\n",
        "<ul>\n  <li>\n    <div class=\"w\">\n      <p>text</p>\n    </div>\n  </li>\n</ul>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"block","pos":{"endColumn":5,"endLine":4,"endOffset":26,"startColumn":2,"startLine":2,"startOffset":10},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":7,"endLine":5,"endOffset":33,"startColumn":3,"startLine":5,"startOffset":29},"type":"text","value":"text"}],"pos":{"endColumn":7,"endLine":5,"endOffset":33,"startColumn":3,"startLine":5,"startOffset":29},"type":"paragraph"}],"pos":{"endColumn":7,"endLine":5,"endOffset":33,"startColumn":3,"startLine":1,"startOffset":2},"type":"div"}],"pos":{"endColumn":7,"endLine":5,"endOffset":33,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":7,"endLine":5,"endOffset":33,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":34,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named three-colon div, indented line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_18() {
    check(
        "> - ::: inner\n>  %% c\n>  text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"inner\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":8,"endLine":2,"endOffset":21,"startColumn":4,"startLine":2,"startOffset":17},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":8,"endLine":3,"endOffset":29,"startColumn":4,"startLine":3,"startOffset":25},"type":"text","value":"text"}],"pos":{"endColumn":8,"endLine":3,"endOffset":29,"startColumn":4,"startLine":3,"startOffset":25},"type":"paragraph"}],"pos":{"endColumn":8,"endLine":3,"endOffset":29,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":8,"endLine":3,"endOffset":29,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":8,"endLine":3,"endOffset":29,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":8,"endLine":3,"endOffset":29,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":30,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named three-colon div, indented line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_19() {
    check(
        "> - ::: inner\n>  %% c\n>   text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"inner\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":8,"endLine":2,"endOffset":21,"startColumn":4,"startLine":2,"startOffset":17},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":9,"endLine":3,"endOffset":30,"startColumn":5,"startLine":3,"startOffset":26},"type":"text","value":"text"}],"pos":{"endColumn":9,"endLine":3,"endOffset":30,"startColumn":5,"startLine":3,"startOffset":26},"type":"paragraph"}],"pos":{"endColumn":9,"endLine":3,"endOffset":30,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":9,"endLine":3,"endOffset":30,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":9,"endLine":3,"endOffset":30,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":9,"endLine":3,"endOffset":30,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":31,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named three-colon div, column-zero line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_20() {
    check(
        "> - ::: inner\n> %% c\n>  text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"inner\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":7,"endLine":2,"endOffset":20,"startColumn":3,"startLine":2,"startOffset":16},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":8,"endLine":3,"endOffset":28,"startColumn":4,"startLine":3,"startOffset":24},"type":"text","value":"text"}],"pos":{"endColumn":8,"endLine":3,"endOffset":28,"startColumn":4,"startLine":3,"startOffset":24},"type":"paragraph"}],"pos":{"endColumn":8,"endLine":3,"endOffset":28,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":8,"endLine":3,"endOffset":28,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":8,"endLine":3,"endOffset":28,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":8,"endLine":3,"endOffset":28,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":29,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named three-colon div, column-zero line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_21() {
    check(
        "> - ::: inner\n> %% c\n>   text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"inner\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":7,"endLine":2,"endOffset":20,"startColumn":3,"startLine":2,"startOffset":16},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":9,"endLine":3,"endOffset":29,"startColumn":5,"startLine":3,"startOffset":25},"type":"text","value":"text"}],"pos":{"endColumn":9,"endLine":3,"endOffset":29,"startColumn":5,"startLine":3,"startOffset":25},"type":"paragraph"}],"pos":{"endColumn":9,"endLine":3,"endOffset":29,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":9,"endLine":3,"endOffset":29,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":9,"endLine":3,"endOffset":29,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":9,"endLine":3,"endOffset":29,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":30,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named three-colon div, three-line comment block, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_22() {
    check(
        "> - ::: inner\n>  %%%\n>  hidden\n>  %%%\n>  text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"inner\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"block","pos":{"endColumn":7,"endLine":4,"endOffset":37,"startColumn":4,"startLine":2,"startOffset":17},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":8,"endLine":5,"endOffset":45,"startColumn":4,"startLine":5,"startOffset":41},"type":"text","value":"text"}],"pos":{"endColumn":8,"endLine":5,"endOffset":45,"startColumn":4,"startLine":5,"startOffset":41},"type":"paragraph"}],"pos":{"endColumn":8,"endLine":5,"endOffset":45,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":8,"endLine":5,"endOffset":45,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":8,"endLine":5,"endOffset":45,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":8,"endLine":5,"endOffset":45,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":46,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named three-colon div, three-line comment block, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_23() {
    check(
        "> - ::: inner\n>  %%%\n>  hidden\n>  %%%\n>   text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"inner\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"block","pos":{"endColumn":7,"endLine":4,"endOffset":37,"startColumn":4,"startLine":2,"startOffset":17},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":9,"endLine":5,"endOffset":46,"startColumn":5,"startLine":5,"startOffset":42},"type":"text","value":"text"}],"pos":{"endColumn":9,"endLine":5,"endOffset":46,"startColumn":5,"startLine":5,"startOffset":42},"type":"paragraph"}],"pos":{"endColumn":9,"endLine":5,"endOffset":46,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":9,"endLine":5,"endOffset":46,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":9,"endLine":5,"endOffset":46,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":9,"endLine":5,"endOffset":46,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":47,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, anonymous three-colon div, indented line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_24() {
    check(
        "> - :::\n>  %% c\n>  text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div>\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":8,"endLine":2,"endOffset":15,"startColumn":4,"startLine":2,"startOffset":11},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":8,"endLine":3,"endOffset":23,"startColumn":4,"startLine":3,"startOffset":19},"type":"text","value":"text"}],"pos":{"endColumn":8,"endLine":3,"endOffset":23,"startColumn":4,"startLine":3,"startOffset":19},"type":"paragraph"}],"pos":{"endColumn":8,"endLine":3,"endOffset":23,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":8,"endLine":3,"endOffset":23,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":8,"endLine":3,"endOffset":23,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":8,"endLine":3,"endOffset":23,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":24,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, anonymous three-colon div, indented line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_25() {
    check(
        "> - :::\n>  %% c\n>   text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div>\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":8,"endLine":2,"endOffset":15,"startColumn":4,"startLine":2,"startOffset":11},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":9,"endLine":3,"endOffset":24,"startColumn":5,"startLine":3,"startOffset":20},"type":"text","value":"text"}],"pos":{"endColumn":9,"endLine":3,"endOffset":24,"startColumn":5,"startLine":3,"startOffset":20},"type":"paragraph"}],"pos":{"endColumn":9,"endLine":3,"endOffset":24,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":9,"endLine":3,"endOffset":24,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":9,"endLine":3,"endOffset":24,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":9,"endLine":3,"endOffset":24,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":25,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, anonymous three-colon div, column-zero line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_26() {
    check(
        "> - :::\n> %% c\n>  text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div>\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":7,"endLine":2,"endOffset":14,"startColumn":3,"startLine":2,"startOffset":10},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":8,"endLine":3,"endOffset":22,"startColumn":4,"startLine":3,"startOffset":18},"type":"text","value":"text"}],"pos":{"endColumn":8,"endLine":3,"endOffset":22,"startColumn":4,"startLine":3,"startOffset":18},"type":"paragraph"}],"pos":{"endColumn":8,"endLine":3,"endOffset":22,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":8,"endLine":3,"endOffset":22,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":8,"endLine":3,"endOffset":22,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":8,"endLine":3,"endOffset":22,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":23,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, anonymous three-colon div, column-zero line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_27() {
    check(
        "> - :::\n> %% c\n>   text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div>\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":7,"endLine":2,"endOffset":14,"startColumn":3,"startLine":2,"startOffset":10},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":9,"endLine":3,"endOffset":23,"startColumn":5,"startLine":3,"startOffset":19},"type":"text","value":"text"}],"pos":{"endColumn":9,"endLine":3,"endOffset":23,"startColumn":5,"startLine":3,"startOffset":19},"type":"paragraph"}],"pos":{"endColumn":9,"endLine":3,"endOffset":23,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":9,"endLine":3,"endOffset":23,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":9,"endLine":3,"endOffset":23,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":9,"endLine":3,"endOffset":23,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":24,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, anonymous three-colon div, three-line comment block, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_28() {
    check(
        "> - :::\n>  %%%\n>  hidden\n>  %%%\n>  text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div>\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"form":"block","pos":{"endColumn":7,"endLine":4,"endOffset":31,"startColumn":4,"startLine":2,"startOffset":11},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":8,"endLine":5,"endOffset":39,"startColumn":4,"startLine":5,"startOffset":35},"type":"text","value":"text"}],"pos":{"endColumn":8,"endLine":5,"endOffset":39,"startColumn":4,"startLine":5,"startOffset":35},"type":"paragraph"}],"pos":{"endColumn":8,"endLine":5,"endOffset":39,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":8,"endLine":5,"endOffset":39,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":8,"endLine":5,"endOffset":39,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":8,"endLine":5,"endOffset":39,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":40,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, anonymous three-colon div, three-line comment block, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_29() {
    check(
        "> - :::\n>  %%%\n>  hidden\n>  %%%\n>   text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div>\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"form":"block","pos":{"endColumn":7,"endLine":4,"endOffset":31,"startColumn":4,"startLine":2,"startOffset":11},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":9,"endLine":5,"endOffset":40,"startColumn":5,"startLine":5,"startOffset":36},"type":"text","value":"text"}],"pos":{"endColumn":9,"endLine":5,"endOffset":40,"startColumn":5,"startLine":5,"startOffset":36},"type":"paragraph"}],"pos":{"endColumn":9,"endLine":5,"endOffset":40,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":9,"endLine":5,"endOffset":40,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":9,"endLine":5,"endOffset":40,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":9,"endLine":5,"endOffset":40,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":41,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named four-colon div, indented line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_30() {
    check(
        "> - :::: w\n>  %% c\n>  text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"w\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":8,"endLine":2,"endOffset":18,"startColumn":4,"startLine":2,"startOffset":14},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":8,"endLine":3,"endOffset":26,"startColumn":4,"startLine":3,"startOffset":22},"type":"text","value":"text"}],"pos":{"endColumn":8,"endLine":3,"endOffset":26,"startColumn":4,"startLine":3,"startOffset":22},"type":"paragraph"}],"pos":{"endColumn":8,"endLine":3,"endOffset":26,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":8,"endLine":3,"endOffset":26,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":8,"endLine":3,"endOffset":26,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":8,"endLine":3,"endOffset":26,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":27,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named four-colon div, indented line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_31() {
    check(
        "> - :::: w\n>  %% c\n>   text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"w\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":8,"endLine":2,"endOffset":18,"startColumn":4,"startLine":2,"startOffset":14},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":9,"endLine":3,"endOffset":27,"startColumn":5,"startLine":3,"startOffset":23},"type":"text","value":"text"}],"pos":{"endColumn":9,"endLine":3,"endOffset":27,"startColumn":5,"startLine":3,"startOffset":23},"type":"paragraph"}],"pos":{"endColumn":9,"endLine":3,"endOffset":27,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":9,"endLine":3,"endOffset":27,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":9,"endLine":3,"endOffset":27,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":9,"endLine":3,"endOffset":27,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":28,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named four-colon div, column-zero line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_32() {
    check(
        "> - :::: w\n> %% c\n>  text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"w\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":7,"endLine":2,"endOffset":17,"startColumn":3,"startLine":2,"startOffset":13},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":8,"endLine":3,"endOffset":25,"startColumn":4,"startLine":3,"startOffset":21},"type":"text","value":"text"}],"pos":{"endColumn":8,"endLine":3,"endOffset":25,"startColumn":4,"startLine":3,"startOffset":21},"type":"paragraph"}],"pos":{"endColumn":8,"endLine":3,"endOffset":25,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":8,"endLine":3,"endOffset":25,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":8,"endLine":3,"endOffset":25,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":8,"endLine":3,"endOffset":25,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":26,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named four-colon div, column-zero line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_33() {
    check(
        "> - :::: w\n> %% c\n>   text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"w\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":7,"endLine":2,"endOffset":17,"startColumn":3,"startLine":2,"startOffset":13},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":9,"endLine":3,"endOffset":26,"startColumn":5,"startLine":3,"startOffset":22},"type":"text","value":"text"}],"pos":{"endColumn":9,"endLine":3,"endOffset":26,"startColumn":5,"startLine":3,"startOffset":22},"type":"paragraph"}],"pos":{"endColumn":9,"endLine":3,"endOffset":26,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":9,"endLine":3,"endOffset":26,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":9,"endLine":3,"endOffset":26,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":9,"endLine":3,"endOffset":26,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":27,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named four-colon div, three-line comment block, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_34() {
    check(
        "> - :::: w\n>  %%%\n>  hidden\n>  %%%\n>  text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"w\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"block","pos":{"endColumn":7,"endLine":4,"endOffset":34,"startColumn":4,"startLine":2,"startOffset":14},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":8,"endLine":5,"endOffset":42,"startColumn":4,"startLine":5,"startOffset":38},"type":"text","value":"text"}],"pos":{"endColumn":8,"endLine":5,"endOffset":42,"startColumn":4,"startLine":5,"startOffset":38},"type":"paragraph"}],"pos":{"endColumn":8,"endLine":5,"endOffset":42,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":8,"endLine":5,"endOffset":42,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":8,"endLine":5,"endOffset":42,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":8,"endLine":5,"endOffset":42,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":43,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 1, named four-colon div, three-line comment block, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_35() {
    check(
        "> - :::: w\n>  %%%\n>  hidden\n>  %%%\n>   text\n",
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"w\">\n        <p>text</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"block","pos":{"endColumn":7,"endLine":4,"endOffset":34,"startColumn":4,"startLine":2,"startOffset":14},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":9,"endLine":5,"endOffset":43,"startColumn":5,"startLine":5,"startOffset":39},"type":"text","value":"text"}],"pos":{"endColumn":9,"endLine":5,"endOffset":43,"startColumn":5,"startLine":5,"startOffset":39},"type":"paragraph"}],"pos":{"endColumn":9,"endLine":5,"endOffset":43,"startColumn":5,"startLine":1,"startOffset":4},"type":"div"}],"pos":{"endColumn":9,"endLine":5,"endOffset":43,"startColumn":3,"startLine":1,"startOffset":2},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":9,"endLine":5,"endOffset":43,"startColumn":3,"startLine":1,"startOffset":2},"spacing":"tight","type":"list"}],"pos":{"endColumn":9,"endLine":5,"endOffset":43,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":44,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named three-colon div, indented line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_36() {
    check(
        "> > - ::: inner\n> >  %% c\n> >  text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"inner\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":10,"endLine":2,"endOffset":25,"startColumn":6,"startLine":2,"startOffset":21},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":10,"endLine":3,"endOffset":35,"startColumn":6,"startLine":3,"startOffset":31},"type":"text","value":"text"}],"pos":{"endColumn":10,"endLine":3,"endOffset":35,"startColumn":6,"startLine":3,"startOffset":31},"type":"paragraph"}],"pos":{"endColumn":10,"endLine":3,"endOffset":35,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":10,"endLine":3,"endOffset":35,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":10,"endLine":3,"endOffset":35,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":10,"endLine":3,"endOffset":35,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":10,"endLine":3,"endOffset":35,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":36,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named three-colon div, indented line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_37() {
    check(
        "> > - ::: inner\n> >  %% c\n> >   text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"inner\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":10,"endLine":2,"endOffset":25,"startColumn":6,"startLine":2,"startOffset":21},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":11,"endLine":3,"endOffset":36,"startColumn":7,"startLine":3,"startOffset":32},"type":"text","value":"text"}],"pos":{"endColumn":11,"endLine":3,"endOffset":36,"startColumn":7,"startLine":3,"startOffset":32},"type":"paragraph"}],"pos":{"endColumn":11,"endLine":3,"endOffset":36,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":11,"endLine":3,"endOffset":36,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":11,"endLine":3,"endOffset":36,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":11,"endLine":3,"endOffset":36,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":11,"endLine":3,"endOffset":36,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":37,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named three-colon div, column-zero line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_38() {
    check(
        "> > - ::: inner\n> > %% c\n> >  text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"inner\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":9,"endLine":2,"endOffset":24,"startColumn":5,"startLine":2,"startOffset":20},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":10,"endLine":3,"endOffset":34,"startColumn":6,"startLine":3,"startOffset":30},"type":"text","value":"text"}],"pos":{"endColumn":10,"endLine":3,"endOffset":34,"startColumn":6,"startLine":3,"startOffset":30},"type":"paragraph"}],"pos":{"endColumn":10,"endLine":3,"endOffset":34,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":10,"endLine":3,"endOffset":34,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":10,"endLine":3,"endOffset":34,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":10,"endLine":3,"endOffset":34,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":10,"endLine":3,"endOffset":34,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":35,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named three-colon div, column-zero line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_39() {
    check(
        "> > - ::: inner\n> > %% c\n> >   text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"inner\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"line","pos":{"endColumn":9,"endLine":2,"endOffset":24,"startColumn":5,"startLine":2,"startOffset":20},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":11,"endLine":3,"endOffset":35,"startColumn":7,"startLine":3,"startOffset":31},"type":"text","value":"text"}],"pos":{"endColumn":11,"endLine":3,"endOffset":35,"startColumn":7,"startLine":3,"startOffset":31},"type":"paragraph"}],"pos":{"endColumn":11,"endLine":3,"endOffset":35,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":11,"endLine":3,"endOffset":35,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":11,"endLine":3,"endOffset":35,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":11,"endLine":3,"endOffset":35,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":11,"endLine":3,"endOffset":35,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":36,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named three-colon div, three-line comment block, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_40() {
    check(
        "> > - ::: inner\n> >  %%%\n> >  hidden\n> >  %%%\n> >  text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"inner\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"block","pos":{"endColumn":9,"endLine":4,"endOffset":45,"startColumn":6,"startLine":2,"startOffset":21},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":10,"endLine":5,"endOffset":55,"startColumn":6,"startLine":5,"startOffset":51},"type":"text","value":"text"}],"pos":{"endColumn":10,"endLine":5,"endOffset":55,"startColumn":6,"startLine":5,"startOffset":51},"type":"paragraph"}],"pos":{"endColumn":10,"endLine":5,"endOffset":55,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":10,"endLine":5,"endOffset":55,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":10,"endLine":5,"endOffset":55,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":10,"endLine":5,"endOffset":55,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":10,"endLine":5,"endOffset":55,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":56,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named three-colon div, three-line comment block, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_41() {
    check(
        "> > - ::: inner\n> >  %%%\n> >  hidden\n> >  %%%\n> >   text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"inner\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["inner"]},"children":[{"form":"block","pos":{"endColumn":9,"endLine":4,"endOffset":45,"startColumn":6,"startLine":2,"startOffset":21},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":11,"endLine":5,"endOffset":56,"startColumn":7,"startLine":5,"startOffset":52},"type":"text","value":"text"}],"pos":{"endColumn":11,"endLine":5,"endOffset":56,"startColumn":7,"startLine":5,"startOffset":52},"type":"paragraph"}],"pos":{"endColumn":11,"endLine":5,"endOffset":56,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":11,"endLine":5,"endOffset":56,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":11,"endLine":5,"endOffset":56,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":11,"endLine":5,"endOffset":56,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":11,"endLine":5,"endOffset":56,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":57,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, anonymous three-colon div, indented line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_42() {
    check(
        "> > - :::\n> >  %% c\n> >  text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div>\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":10,"endLine":2,"endOffset":19,"startColumn":6,"startLine":2,"startOffset":15},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":10,"endLine":3,"endOffset":29,"startColumn":6,"startLine":3,"startOffset":25},"type":"text","value":"text"}],"pos":{"endColumn":10,"endLine":3,"endOffset":29,"startColumn":6,"startLine":3,"startOffset":25},"type":"paragraph"}],"pos":{"endColumn":10,"endLine":3,"endOffset":29,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":10,"endLine":3,"endOffset":29,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":10,"endLine":3,"endOffset":29,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":10,"endLine":3,"endOffset":29,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":10,"endLine":3,"endOffset":29,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":30,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, anonymous three-colon div, indented line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_43() {
    check(
        "> > - :::\n> >  %% c\n> >   text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div>\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":10,"endLine":2,"endOffset":19,"startColumn":6,"startLine":2,"startOffset":15},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":11,"endLine":3,"endOffset":30,"startColumn":7,"startLine":3,"startOffset":26},"type":"text","value":"text"}],"pos":{"endColumn":11,"endLine":3,"endOffset":30,"startColumn":7,"startLine":3,"startOffset":26},"type":"paragraph"}],"pos":{"endColumn":11,"endLine":3,"endOffset":30,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":11,"endLine":3,"endOffset":30,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":11,"endLine":3,"endOffset":30,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":11,"endLine":3,"endOffset":30,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":11,"endLine":3,"endOffset":30,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":31,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, anonymous three-colon div, column-zero line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_44() {
    check(
        "> > - :::\n> > %% c\n> >  text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div>\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":9,"endLine":2,"endOffset":18,"startColumn":5,"startLine":2,"startOffset":14},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":10,"endLine":3,"endOffset":28,"startColumn":6,"startLine":3,"startOffset":24},"type":"text","value":"text"}],"pos":{"endColumn":10,"endLine":3,"endOffset":28,"startColumn":6,"startLine":3,"startOffset":24},"type":"paragraph"}],"pos":{"endColumn":10,"endLine":3,"endOffset":28,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":10,"endLine":3,"endOffset":28,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":10,"endLine":3,"endOffset":28,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":10,"endLine":3,"endOffset":28,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":10,"endLine":3,"endOffset":28,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":29,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, anonymous three-colon div, column-zero line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_45() {
    check(
        "> > - :::\n> > %% c\n> >   text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div>\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"children":[{"form":"line","pos":{"endColumn":9,"endLine":2,"endOffset":18,"startColumn":5,"startLine":2,"startOffset":14},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":11,"endLine":3,"endOffset":29,"startColumn":7,"startLine":3,"startOffset":25},"type":"text","value":"text"}],"pos":{"endColumn":11,"endLine":3,"endOffset":29,"startColumn":7,"startLine":3,"startOffset":25},"type":"paragraph"}],"pos":{"endColumn":11,"endLine":3,"endOffset":29,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":11,"endLine":3,"endOffset":29,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":11,"endLine":3,"endOffset":29,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":11,"endLine":3,"endOffset":29,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":11,"endLine":3,"endOffset":29,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":30,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, anonymous three-colon div, three-line comment block, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_46() {
    check(
        "> > - :::\n> >  %%%\n> >  hidden\n> >  %%%\n> >  text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div>\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"children":[{"form":"block","pos":{"endColumn":9,"endLine":4,"endOffset":39,"startColumn":6,"startLine":2,"startOffset":15},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":10,"endLine":5,"endOffset":49,"startColumn":6,"startLine":5,"startOffset":45},"type":"text","value":"text"}],"pos":{"endColumn":10,"endLine":5,"endOffset":49,"startColumn":6,"startLine":5,"startOffset":45},"type":"paragraph"}],"pos":{"endColumn":10,"endLine":5,"endOffset":49,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":10,"endLine":5,"endOffset":49,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":10,"endLine":5,"endOffset":49,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":10,"endLine":5,"endOffset":49,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":10,"endLine":5,"endOffset":49,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":50,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, anonymous three-colon div, three-line comment block, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_47() {
    check(
        "> > - :::\n> >  %%%\n> >  hidden\n> >  %%%\n> >   text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div>\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"children":[{"form":"block","pos":{"endColumn":9,"endLine":4,"endOffset":39,"startColumn":6,"startLine":2,"startOffset":15},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":11,"endLine":5,"endOffset":50,"startColumn":7,"startLine":5,"startOffset":46},"type":"text","value":"text"}],"pos":{"endColumn":11,"endLine":5,"endOffset":50,"startColumn":7,"startLine":5,"startOffset":46},"type":"paragraph"}],"pos":{"endColumn":11,"endLine":5,"endOffset":50,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":11,"endLine":5,"endOffset":50,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":11,"endLine":5,"endOffset":50,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":11,"endLine":5,"endOffset":50,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":11,"endLine":5,"endOffset":50,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":51,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named four-colon div, indented line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_48() {
    check(
        "> > - :::: w\n> >  %% c\n> >  text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"w\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":10,"endLine":2,"endOffset":22,"startColumn":6,"startLine":2,"startOffset":18},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":10,"endLine":3,"endOffset":32,"startColumn":6,"startLine":3,"startOffset":28},"type":"text","value":"text"}],"pos":{"endColumn":10,"endLine":3,"endOffset":32,"startColumn":6,"startLine":3,"startOffset":28},"type":"paragraph"}],"pos":{"endColumn":10,"endLine":3,"endOffset":32,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":10,"endLine":3,"endOffset":32,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":10,"endLine":3,"endOffset":32,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":10,"endLine":3,"endOffset":32,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":10,"endLine":3,"endOffset":32,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":33,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named four-colon div, indented line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_49() {
    check(
        "> > - :::: w\n> >  %% c\n> >   text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"w\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":10,"endLine":2,"endOffset":22,"startColumn":6,"startLine":2,"startOffset":18},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":11,"endLine":3,"endOffset":33,"startColumn":7,"startLine":3,"startOffset":29},"type":"text","value":"text"}],"pos":{"endColumn":11,"endLine":3,"endOffset":33,"startColumn":7,"startLine":3,"startOffset":29},"type":"paragraph"}],"pos":{"endColumn":11,"endLine":3,"endOffset":33,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":11,"endLine":3,"endOffset":33,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":11,"endLine":3,"endOffset":33,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":11,"endLine":3,"endOffset":33,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":11,"endLine":3,"endOffset":33,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":34,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named four-colon div, column-zero line comment, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_50() {
    check(
        "> > - :::: w\n> > %% c\n> >  text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"w\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":9,"endLine":2,"endOffset":21,"startColumn":5,"startLine":2,"startOffset":17},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":10,"endLine":3,"endOffset":31,"startColumn":6,"startLine":3,"startOffset":27},"type":"text","value":"text"}],"pos":{"endColumn":10,"endLine":3,"endOffset":31,"startColumn":6,"startLine":3,"startOffset":27},"type":"paragraph"}],"pos":{"endColumn":10,"endLine":3,"endOffset":31,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":10,"endLine":3,"endOffset":31,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":10,"endLine":3,"endOffset":31,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":10,"endLine":3,"endOffset":31,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":10,"endLine":3,"endOffset":31,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":32,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named four-colon div, column-zero line comment, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_51() {
    check(
        "> > - :::: w\n> > %% c\n> >   text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"w\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"line","pos":{"endColumn":9,"endLine":2,"endOffset":21,"startColumn":5,"startLine":2,"startOffset":17},"type":"comment","value":"c"},{"children":[{"pos":{"endColumn":11,"endLine":3,"endOffset":32,"startColumn":7,"startLine":3,"startOffset":28},"type":"text","value":"text"}],"pos":{"endColumn":11,"endLine":3,"endOffset":32,"startColumn":7,"startLine":3,"startOffset":28},"type":"paragraph"}],"pos":{"endColumn":11,"endLine":3,"endOffset":32,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":11,"endLine":3,"endOffset":32,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":11,"endLine":3,"endOffset":32,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":11,"endLine":3,"endOffset":32,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":11,"endLine":3,"endOffset":32,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":33,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named four-colon div, three-line comment block, one-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_52() {
    check(
        "> > - :::: w\n> >  %%%\n> >  hidden\n> >  %%%\n> >  text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"w\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"block","pos":{"endColumn":9,"endLine":4,"endOffset":42,"startColumn":6,"startLine":2,"startOffset":18},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":10,"endLine":5,"endOffset":52,"startColumn":6,"startLine":5,"startOffset":48},"type":"text","value":"text"}],"pos":{"endColumn":10,"endLine":5,"endOffset":52,"startColumn":6,"startLine":5,"startOffset":48},"type":"paragraph"}],"pos":{"endColumn":10,"endLine":5,"endOffset":52,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":10,"endLine":5,"endOffset":52,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":10,"endLine":5,"endOffset":52,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":10,"endLine":5,"endOffset":52,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":10,"endLine":5,"endOffset":52,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":53,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}

// quote depth 2, named four-colon div, three-line comment block, two-space tail: complete HTML and AST for the source with its comment.
#[test]
fn compat01_below_53() {
    check(
        "> > - :::: w\n> >  %%%\n> >  hidden\n> >  %%%\n> >   text\n",
        "<blockquote>\n  <blockquote>\n    <ul>\n      <li>\n        <div class=\"w\">\n          <p>text</p>\n        </div>\n      </li>\n    </ul>\n  </blockquote>\n</blockquote>",
        r#"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"children":[{"attrs":{"classes":["w"]},"children":[{"form":"block","pos":{"endColumn":9,"endLine":4,"endOffset":42,"startColumn":6,"startLine":2,"startOffset":18},"type":"comment","value":"hidden"},{"children":[{"pos":{"endColumn":11,"endLine":5,"endOffset":53,"startColumn":7,"startLine":5,"startOffset":49},"type":"text","value":"text"}],"pos":{"endColumn":11,"endLine":5,"endOffset":53,"startColumn":7,"startLine":5,"startOffset":49},"type":"paragraph"}],"pos":{"endColumn":11,"endLine":5,"endOffset":53,"startColumn":7,"startLine":1,"startOffset":6},"type":"div"}],"pos":{"endColumn":11,"endLine":5,"endOffset":53,"startColumn":5,"startLine":1,"startOffset":4},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":11,"endLine":5,"endOffset":53,"startColumn":5,"startLine":1,"startOffset":4},"spacing":"tight","type":"list"}],"pos":{"endColumn":11,"endLine":5,"endOffset":53,"startColumn":3,"startLine":1,"startOffset":2},"type":"block_quote"}],"pos":{"endColumn":11,"endLine":5,"endOffset":53,"startColumn":1,"startLine":1,"startOffset":0},"type":"block_quote"}],"srcByteLength":54,"stages":["referenceResolution","tableAlignment"],"type":"document"}"#,
    );
}
