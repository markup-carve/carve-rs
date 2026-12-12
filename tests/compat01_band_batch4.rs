//! Complete HTML and AST pins for preserved 0.1.14 band-comment fixtures.
use carve::api::{self, ParseOptions};
use carve::{RenderOptions, render};

fn check(source: &str, expected_html: &str, expected_tree: &str) {
    assert_eq!(render(source, &RenderOptions::default()), expected_html);
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    assert_eq!(api::encode_tree(&tree), expected_tree);
}

// band comment fixture row 14: complete HTML and AST.
#[test]
fn compat01_band_14() {
    check(
        "- t\n\n  %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":4,"endOffset":14,"startColumn":3,"startLine":3,"startOffset":7},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":4,"endOffset":14,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":4,"endLine":4,"endOffset":14,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":15,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 16: complete HTML and AST.
#[test]
fn compat01_band_16() {
    check(
        "- t\n\n\n  %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":5,"endOffset":15,"startColumn":3,"startLine":4,"startOffset":8},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":5,"endOffset":15,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":4,"endLine":5,"endOffset":15,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":16,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 18: complete HTML and AST.
#[test]
fn compat01_band_18() {
    check(
        "- t\n\n   %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":4,"endOffset":15,"startColumn":4,"startLine":3,"startOffset":8},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":4,"endOffset":15,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":4,"endLine":4,"endOffset":15,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":16,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 20: complete HTML and AST.
#[test]
fn compat01_band_20() {
    check(
        "- t\n\n\n   %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":5,"endOffset":16,"startColumn":4,"startLine":4,"startOffset":9},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":5,"endOffset":16,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":4,"endLine":5,"endOffset":16,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":17,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 22: complete HTML and AST.
#[test]
fn compat01_band_22() {
    check(
        "- t\n\n    %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":4,"endOffset":16,"startColumn":5,"startLine":3,"startOffset":9},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":4,"endOffset":16,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":4,"endLine":4,"endOffset":16,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":17,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 24: complete HTML and AST.
#[test]
fn compat01_band_24() {
    check(
        "- t\n\n\n    %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":5,"endOffset":17,"startColumn":5,"startLine":4,"startOffset":10},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":5,"endOffset":17,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"-","kind":"bullet"},"pos":{"endColumn":4,"endLine":5,"endOffset":17,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":18,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 38: complete HTML and AST.
#[test]
fn compat01_band_38() {
    check(
        "* t\n\n  %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":4,"endOffset":14,"startColumn":3,"startLine":3,"startOffset":7},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":4,"endOffset":14,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"*","kind":"bullet"},"pos":{"endColumn":4,"endLine":4,"endOffset":14,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":15,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 40: complete HTML and AST.
#[test]
fn compat01_band_40() {
    check(
        "* t\n\n\n  %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":5,"endOffset":15,"startColumn":3,"startLine":4,"startOffset":8},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":5,"endOffset":15,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"*","kind":"bullet"},"pos":{"endColumn":4,"endLine":5,"endOffset":15,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":16,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 42: complete HTML and AST.
#[test]
fn compat01_band_42() {
    check(
        "* t\n\n   %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":4,"endOffset":15,"startColumn":4,"startLine":3,"startOffset":8},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":4,"endOffset":15,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"*","kind":"bullet"},"pos":{"endColumn":4,"endLine":4,"endOffset":15,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":16,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 44: complete HTML and AST.
#[test]
fn compat01_band_44() {
    check(
        "* t\n\n\n   %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":5,"endOffset":16,"startColumn":4,"startLine":4,"startOffset":9},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":5,"endOffset":16,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"*","kind":"bullet"},"pos":{"endColumn":4,"endLine":5,"endOffset":16,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":17,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 46: complete HTML and AST.
#[test]
fn compat01_band_46() {
    check(
        "* t\n\n    %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":4,"endOffset":16,"startColumn":5,"startLine":3,"startOffset":9},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":4,"endOffset":16,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"*","kind":"bullet"},"pos":{"endColumn":4,"endLine":4,"endOffset":16,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":17,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 48: complete HTML and AST.
#[test]
fn compat01_band_48() {
    check(
        "* t\n\n\n    %%%\n  z\n",
        "<ul>\n  <li>t</li>\n</ul>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"text","value":"t"}],"pos":{"endColumn":4,"endLine":1,"endOffset":3,"startColumn":3,"startLine":1,"startOffset":2},"type":"paragraph"},{"form":"block","pos":{"endColumn":4,"endLine":5,"endOffset":17,"startColumn":5,"startLine":4,"startOffset":10},"type":"comment","value":"z"}],"pos":{"endColumn":4,"endLine":5,"endOffset":17,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"char":"*","kind":"bullet"},"pos":{"endColumn":4,"endLine":5,"endOffset":17,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":18,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 68: complete HTML and AST.
#[test]
fn compat01_band_68() {
    check(
        "1. t\n\n   %%%\n   z\n",
        "<ol>\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"text","value":"t"}],"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"paragraph"},{"form":"block","pos":{"endColumn":5,"endLine":4,"endOffset":17,"startColumn":4,"startLine":3,"startOffset":9},"type":"comment","value":"z"}],"pos":{"endColumn":5,"endLine":4,"endOffset":17,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","style":"1"},"pos":{"endColumn":5,"endLine":4,"endOffset":17,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":18,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 70: complete HTML and AST.
#[test]
fn compat01_band_70() {
    check(
        "1. t\n\n\n   %%%\n   z\n",
        "<ol>\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"text","value":"t"}],"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"paragraph"},{"form":"block","pos":{"endColumn":5,"endLine":5,"endOffset":18,"startColumn":4,"startLine":4,"startOffset":10},"type":"comment","value":"z"}],"pos":{"endColumn":5,"endLine":5,"endOffset":18,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","style":"1"},"pos":{"endColumn":5,"endLine":5,"endOffset":18,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":19,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 74: complete HTML and AST.
#[test]
fn compat01_band_74() {
    check(
        "1. t\n\n    %%%\n   z\n",
        "<ol>\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"text","value":"t"}],"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"paragraph"},{"form":"block","pos":{"endColumn":5,"endLine":4,"endOffset":18,"startColumn":5,"startLine":3,"startOffset":10},"type":"comment","value":"z"}],"pos":{"endColumn":5,"endLine":4,"endOffset":18,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","style":"1"},"pos":{"endColumn":5,"endLine":4,"endOffset":18,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":19,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 76: complete HTML and AST.
#[test]
fn compat01_band_76() {
    check(
        "1. t\n\n\n    %%%\n   z\n",
        "<ol>\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"text","value":"t"}],"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"paragraph"},{"form":"block","pos":{"endColumn":5,"endLine":5,"endOffset":19,"startColumn":5,"startLine":4,"startOffset":11},"type":"comment","value":"z"}],"pos":{"endColumn":5,"endLine":5,"endOffset":19,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","style":"1"},"pos":{"endColumn":5,"endLine":5,"endOffset":19,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":20,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 80: complete HTML and AST.
#[test]
fn compat01_band_80() {
    check(
        "1. t\n\n     %%%\n   z\n",
        "<ol>\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"text","value":"t"}],"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"paragraph"},{"form":"block","pos":{"endColumn":5,"endLine":4,"endOffset":19,"startColumn":6,"startLine":3,"startOffset":11},"type":"comment","value":"z"}],"pos":{"endColumn":5,"endLine":4,"endOffset":19,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","style":"1"},"pos":{"endColumn":5,"endLine":4,"endOffset":19,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":20,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 82: complete HTML and AST.
#[test]
fn compat01_band_82() {
    check(
        "1. t\n\n\n     %%%\n   z\n",
        "<ol>\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"text","value":"t"}],"pos":{"endColumn":5,"endLine":1,"endOffset":4,"startColumn":4,"startLine":1,"startOffset":3},"type":"paragraph"},{"form":"block","pos":{"endColumn":5,"endLine":5,"endOffset":20,"startColumn":6,"startLine":4,"startOffset":12},"type":"comment","value":"z"}],"pos":{"endColumn":5,"endLine":5,"endOffset":20,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","style":"1"},"pos":{"endColumn":5,"endLine":5,"endOffset":20,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":21,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 110: complete HTML and AST.
#[test]
fn compat01_band_110() {
    check(
        "10. t\n\n    %%%\n    z\n",
        "<ol start=\"10\">\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"text","value":"t"}],"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"paragraph"},{"form":"block","pos":{"endColumn":6,"endLine":4,"endOffset":20,"startColumn":5,"startLine":3,"startOffset":11},"type":"comment","value":"z"}],"pos":{"endColumn":6,"endLine":4,"endOffset":20,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","start":10,"style":"1"},"pos":{"endColumn":6,"endLine":4,"endOffset":20,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":21,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 112: complete HTML and AST.
#[test]
fn compat01_band_112() {
    check(
        "10. t\n\n\n    %%%\n    z\n",
        "<ol start=\"10\">\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"text","value":"t"}],"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"paragraph"},{"form":"block","pos":{"endColumn":6,"endLine":5,"endOffset":21,"startColumn":5,"startLine":4,"startOffset":12},"type":"comment","value":"z"}],"pos":{"endColumn":6,"endLine":5,"endOffset":21,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","start":10,"style":"1"},"pos":{"endColumn":6,"endLine":5,"endOffset":21,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":22,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 118: complete HTML and AST.
#[test]
fn compat01_band_118() {
    check(
        "10. t\n\n     %%%\n    z\n",
        "<ol start=\"10\">\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"text","value":"t"}],"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"paragraph"},{"form":"block","pos":{"endColumn":6,"endLine":4,"endOffset":21,"startColumn":6,"startLine":3,"startOffset":12},"type":"comment","value":"z"}],"pos":{"endColumn":6,"endLine":4,"endOffset":21,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","start":10,"style":"1"},"pos":{"endColumn":6,"endLine":4,"endOffset":21,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":22,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 120: complete HTML and AST.
#[test]
fn compat01_band_120() {
    check(
        "10. t\n\n\n     %%%\n    z\n",
        "<ol start=\"10\">\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"text","value":"t"}],"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"paragraph"},{"form":"block","pos":{"endColumn":6,"endLine":5,"endOffset":22,"startColumn":6,"startLine":4,"startOffset":13},"type":"comment","value":"z"}],"pos":{"endColumn":6,"endLine":5,"endOffset":22,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","start":10,"style":"1"},"pos":{"endColumn":6,"endLine":5,"endOffset":22,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":23,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 126: complete HTML and AST.
#[test]
fn compat01_band_126() {
    check(
        "10. t\n\n      %%%\n    z\n",
        "<ol start=\"10\">\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"text","value":"t"}],"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"paragraph"},{"form":"block","pos":{"endColumn":6,"endLine":4,"endOffset":22,"startColumn":7,"startLine":3,"startOffset":13},"type":"comment","value":"z"}],"pos":{"endColumn":6,"endLine":4,"endOffset":22,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","start":10,"style":"1"},"pos":{"endColumn":6,"endLine":4,"endOffset":22,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":23,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}

// band comment fixture row 128: complete HTML and AST.
#[test]
fn compat01_band_128() {
    check(
        "10. t\n\n\n      %%%\n    z\n",
        "<ol start=\"10\">\n  <li>t</li>\n</ol>",
        r########"{"astVersion":"3.0","children":[{"children":[{"children":[{"children":[{"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"text","value":"t"}],"pos":{"endColumn":6,"endLine":1,"endOffset":5,"startColumn":5,"startLine":1,"startOffset":4},"type":"paragraph"},{"form":"block","pos":{"endColumn":6,"endLine":5,"endOffset":23,"startColumn":7,"startLine":4,"startOffset":14},"type":"comment","value":"z"}],"pos":{"endColumn":6,"endLine":5,"endOffset":23,"startColumn":1,"startLine":1,"startOffset":0},"type":"list_item"}],"marker":{"delimiter":".","kind":"ordered","start":10,"style":"1"},"pos":{"endColumn":6,"endLine":5,"endOffset":23,"startColumn":1,"startLine":1,"startOffset":0},"spacing":"tight","type":"list"}],"srcByteLength":24,"stages":["referenceResolution","tableAlignment"],"type":"document"}"########,
    );
}
