//! Complete HTML pins for preserved native Markdown destination fixtures.
use carve::api::{Carve, MarkdownImportOptions};
use carve::{RenderOptions, render};

fn html(source: &str) -> String {
    let imported = Carve::new()
        .import_document(source, MarkdownImportOptions::default())
        .expect("import");
    render(&imported.source, &RenderOptions::default())
}

// native destination fixture row 0: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_0() {
    assert_eq!(html("[a](/x()"), "<p>[a](/x()</p>");
}

// native destination fixture row 4: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_4() {
    assert_eq!(html("[a](/x(()"), "<p>[a](/x(()</p>");
}

// native destination fixture row 8: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_8() {
    assert_eq!(html("[a](/x[a](/u)"), "<p>[a](/x<a href=\"/u\">a</a></p>");
}

// native destination fixture row 12: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_12() {
    assert_eq!(html("[a](/x(a))"), "<p><a href=\"/x(a)\">a</a></p>");
}

// native destination fixture row 13: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_13() {
    assert_eq!(
        html("[a](/x(a) \"t\")"),
        "<p><a href=\"/x(a)\" title=\"t\">a</a></p>"
    );
}

// native destination fixture row 14: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_14() {
    assert_eq!(
        html("[a](/x(a) 't')"),
        "<p><a href=\"/x(a)\" title=\"t\">a</a></p>"
    );
}

// native destination fixture row 15: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_15() {
    assert_eq!(
        html("[a](/x(a) (t))"),
        "<p><a href=\"/x(a)\" title=\"t\">a</a></p>"
    );
}

// native destination fixture row 16: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_16() {
    assert_eq!(html("[a](/x\\()"), "<p><a href=\"/x(\">a</a></p>");
}

// native destination fixture row 17: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_17() {
    assert_eq!(
        html("[a](/x\\( \"t\")"),
        "<p><a href=\"/x(\" title=\"t\">a</a></p>"
    );
}

// native destination fixture row 18: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_18() {
    assert_eq!(
        html("[a](/x\\( 't')"),
        "<p><a href=\"/x(\" title=\"t\">a</a></p>"
    );
}

// native destination fixture row 19: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_19() {
    assert_eq!(
        html("[a](/x\\( (t))"),
        "<p><a href=\"/x(\" title=\"t\">a</a></p>"
    );
}

// native destination fixture row 24: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_24() {
    assert_eq!(html("![a](/x()"), "<p>![a](/x()</p>");
}

// native destination fixture row 28: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_28() {
    assert_eq!(html("![a](/x(()"), "<p>![a](/x(()</p>");
}

// native destination fixture row 32: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_32() {
    assert_eq!(html("![a](/x[a](/u)"), "<p>![a](/x<a href=\"/u\">a</a></p>");
}

// native destination fixture row 36: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_36() {
    assert_eq!(html("![a](/x(a))"), "<img src=\"/x(a)\" alt=\"a\">");
}

// native destination fixture row 37: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_37() {
    assert_eq!(
        html("![a](/x(a) \"t\")"),
        "<img src=\"/x(a)\" alt=\"a\" title=\"t\">"
    );
}

// native destination fixture row 38: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_38() {
    assert_eq!(
        html("![a](/x(a) 't')"),
        "<img src=\"/x(a)\" alt=\"a\" title=\"t\">"
    );
}

// native destination fixture row 39: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_39() {
    assert_eq!(
        html("![a](/x(a) (t))"),
        "<img src=\"/x(a)\" alt=\"a\" title=\"t\">"
    );
}

// native destination fixture row 40: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_40() {
    assert_eq!(html("![a](/x\\()"), "<img src=\"/x(\" alt=\"a\">");
}

// native destination fixture row 41: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_41() {
    assert_eq!(
        html("![a](/x\\( \"t\")"),
        "<img src=\"/x(\" alt=\"a\" title=\"t\">"
    );
}

// native destination fixture row 42: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_42() {
    assert_eq!(
        html("![a](/x\\( 't')"),
        "<img src=\"/x(\" alt=\"a\" title=\"t\">"
    );
}

// native destination fixture row 43: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_43() {
    assert_eq!(
        html("![a](/x\\( (t))"),
        "<img src=\"/x(\" alt=\"a\" title=\"t\">"
    );
}

// native destination fixture row 48: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_48() {
    assert_eq!(
        html("(see [docs](/guide), \"Setup\")"),
        "<p>(see <a href=\"/guide\">docs</a>, \"Setup\")</p>"
    );
}

// native destination fixture row 49: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_49() {
    assert_eq!(
        html("[a](/x)[b](/y \"t\")"),
        "<p><a href=\"/x\">a</a><a href=\"/y\" title=\"t\">b</a></p>"
    );
}

// native destination fixture row 50: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_50() {
    assert_eq!(
        html("[a](/x(y)) \"t\")"),
        "<p><a href=\"/x(y)\">a</a> \"t\")</p>"
    );
}

// native destination fixture row 51: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_51() {
    assert_eq!(
        html("![a](/x), \"t\")"),
        "<p><img src=\"/x\" alt=\"a\">, \"t\")</p>"
    );
}

// native destination fixture row 56: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_56() {
    assert_eq!(
        html("[a](/x(a(b)c) \"t\")"),
        "<p><a href=\"/x(a(b)c)\" title=\"t\">a</a></p>"
    );
}

// native destination fixture row 60: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_60() {
    assert_eq!(
        html("`[a](/x( \"t\")`"),
        "<p><code>[a](/x( \"t\")</code></p>"
    );
}

// native destination fixture row 64: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_64() {
    assert_eq!(
        html("![a [b ![c](/x)](oops](/i)"),
        "<img src=\"/i\" alt=\"a [b c](oops\">"
    );
}

// native destination fixture row 70: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_70() {
    assert_eq!(
        html("[a](/x)[b](/y)"),
        "<p><a href=\"/x\">a</a><a href=\"/y\">b</a></p>"
    );
}

// native destination fixture row 71: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_71() {
    assert_eq!(
        html("> [a](/x`c d`( \"t\")"),
        "<blockquote><p>[a](/x<code>c d</code>( \"t\")</p></blockquote>"
    );
}

// native destination fixture row 72: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_72() {
    assert_eq!(
        html("> [a](/x`c d`)"),
        "<blockquote><p>[a](/x<code>c d</code>)</p></blockquote>"
    );
}

// native destination fixture row 73: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_73() {
    assert_eq!(
        html("- [a](/x`c d`( \"t\")"),
        "<ul>\n  <li>[a](/x<code>c d</code>( \"t\")</li>\n</ul>"
    );
}

// native destination fixture row 74: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_74() {
    assert_eq!(
        html("- [a](/x`c d`)"),
        "<ul>\n  <li>[a](/x<code>c d</code>)</li>\n</ul>"
    );
}

// native destination fixture row 75: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_75() {
    assert_eq!(
        html("> [a](/x`c\n> d`( \"t\")"),
        "<blockquote><p>[a](/x<code>c d</code>( \"t\")</p></blockquote>"
    );
}

// native destination fixture row 76: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_76() {
    assert_eq!(
        html("- [a](/x`c\n  d`( \"t\")"),
        "<ul>\n  <li>[a](/x<code>c d</code>( \"t\")</li>\n</ul>"
    );
}

// native destination fixture row 77: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_77() {
    assert_eq!(
        html("[o [a](/x`c d`( \"t\") p](/u)"),
        "<p><a href=\"/u\">o [a](/x<code>c d</code>( \"t\") p</a></p>"
    );
}

// native destination fixture row 78: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_78() {
    assert_eq!(
        html("[o [a](/x`c d`) p](/u)"),
        "<p><a href=\"/u\">o [a](/x<code>c d</code>) p</a></p>"
    );
}

// native destination fixture row 79: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_79() {
    assert_eq!(
        html("![a](/x`c d`( \"t\")"),
        "<p>![a](/x<code>c d</code>( \"t\")</p>"
    );
}

// native destination fixture row 80: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_80() {
    assert_eq!(
        html("> ![a](/x`c d`( \"t\")"),
        "<blockquote><p>![a](/x<code>c d</code>( \"t\")</p></blockquote>"
    );
}

// native destination fixture row 81: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_81() {
    assert_eq!(
        html("[o ![a](/x`c d`( \"t\") p](/u)"),
        "<p><a href=\"/u\">o ![a](/x<code>c d</code>( \"t\") p</a></p>"
    );
}

// native destination fixture row 82: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_82() {
    assert_eq!(
        html("> [o [a](/x`c d`( \"t\") p](/u)"),
        "<blockquote><p><a href=\"/u\">o [a](/x<code>c d</code>( \"t\") p</a></p></blockquote>"
    );
}

// native destination fixture row 84: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_84() {
    assert_eq!(
        html("[o [a](/x \"t`\")`\") p](/u)"),
        "<p>[o <a href=\"/x\" title=\"t`\">a</a>`\") p](/u)</p>"
    );
}

// native destination fixture row 86: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_86() {
    assert_eq!(
        html("[a](/x`c\\ d`( \"t\")"),
        "<p>[a](/x<code>c\\ d</code>( \"t\")</p>"
    );
}

// native destination fixture row 87: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_87() {
    assert_eq!(
        html("[o [a](/x`c\\ d`( \"t\") p](/u)"),
        "<p><a href=\"/u\">o [a](/x<code>c\\ d</code>( \"t\") p</a></p>"
    );
}

// native destination fixture row 88: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_88() {
    assert_eq!(
        html("> [o [a](/x`c\\ d`( \"t\") p](/u)"),
        "<blockquote><p><a href=\"/u\">o [a](/x<code>c\\ d</code>( \"t\") p</a></p></blockquote>"
    );
}

// native destination fixture row 89: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_89() {
    assert_eq!(
        html("- [o [a](/x`c\\ d`( \"t\") p](/u)"),
        "<ul>\n  <li><a href=\"/u\">o [a](/x<code>c\\ d</code>( \"t\") p</a></li>\n</ul>"
    );
}

// native destination fixture row 90: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_90() {
    assert_eq!(
        html("[o [a][r] p](/x`c`( \"t\")\n\n[r]: /r"),
        "<p>[o <a href=\"/r\">a</a> p](/x<code>c</code>( \"t\")</p>"
    );
}

// native destination fixture row 91: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_91() {
    assert_eq!(
        html("[o [a] p](/x`c`( \"t\")\n\n[a]: /a"),
        "<p>[o <a href=\"/a\">a</a> p](/x<code>c</code>( \"t\")</p>"
    );
}

// native destination fixture row 92: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_92() {
    assert_eq!(html("`[a](/x`)`"), "<p><code>[a](/x</code>)`</p>");
}

// native destination fixture row 97: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_97() {
    assert_eq!(html("[a](<\\_>)"), "<p><a href=\"_\">a</a></p>");
}

// native destination fixture row 102: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_102() {
    assert_eq!(
        html("[r](/x`c d`[e]())\n\n[r]: /u"),
        "<p><a href=\"/u\">r</a>(/x<code>c d</code><a href=\"\">e</a>)</p>"
    );
}

// native destination fixture row 103: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_103() {
    assert_eq!(
        html("![r](/x`c d`[e]())\n\n[r]: /u"),
        "<p><img src=\"/u\" alt=\"r\">(/x<code>c d</code><a href=\"\">e</a>)</p>"
    );
}

// native destination fixture row 106: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_106() {
    assert_eq!(
        html("![*r*](/y`c d`)\n\n[r]: /u"),
        "<p>![<em>r</em>](/y<code>c d</code>)</p>"
    );
}

// native destination fixture row 107: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_107() {
    assert_eq!(
        html("![*r*](/y`c d`)\n\n[*r*]: /u"),
        "<p><img src=\"/u\" alt=\"r\">(/y<code>c d</code>)</p>"
    );
}

// native destination fixture row 108: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_108() {
    assert_eq!(
        html("![x [r]](/y`c d`)\n\n[r]: /u\n[x r]: /other"),
        "<p>![x <a href=\"/u\">r</a>](/y<code>c d</code>)</p>"
    );
}

// native destination fixture row 109: 0.1.14 normalized HTML shape equals the fixture.
#[test]
fn compat01_native_109() {
    assert_eq!(
        html("![a [b](/x`c d`) e](/i)"),
        "<img src=\"/i\" alt=\"a [b](/xc d) e\">"
    );
}
