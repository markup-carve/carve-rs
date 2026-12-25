//! Complete HTML pins for preserved URL and CSS safety assertions.
use carve::{RenderOptions, render};

// Tagged 0.1.14 security row 0: exact HTML.
#[test]
fn compat01_security_0() {
    assert_eq!(
        render(
            "[x](\u{feff}javascript:alert(1))",
            &RenderOptions::default()
        ),
        "<p><a href=\"\">x</a></p>"
    );
}

// Tagged 0.1.14 security row 2: exact HTML.
#[test]
fn compat01_security_2() {
    assert_eq!(
        render("[x](https://e.com)", &RenderOptions::default()),
        "<p><a href=\"https://e.com\">x</a></p>"
    );
}

// Tagged 0.1.14 security row 3: exact HTML.
#[test]
fn compat01_security_3() {
    assert_eq!(
        render("[x](javascript:alert(1))", &RenderOptions::default()),
        "<p><a href=\"\">x</a></p>"
    );
}

// Tagged 0.1.14 security row 4: exact HTML.
#[test]
fn compat01_security_4() {
    assert_eq!(
        render("![i](javascript:alert(1))", &RenderOptions::default()),
        "<img src=\"\" alt=\"i\">"
    );
}

// Tagged 0.1.14 security row 5: exact HTML.
#[test]
fn compat01_security_5() {
    assert_eq!(
        render("[x](data:text/html,foo)", &RenderOptions::default()),
        "<p><a href=\"\">x</a></p>"
    );
}

// Tagged 0.1.14 security row 6: exact HTML.
#[test]
fn compat01_security_6() {
    assert_eq!(
        render("[c](tel:+1)", &RenderOptions::default()),
        "<p><a href=\"tel:+1\">c</a></p>"
    );
}

// Tagged 0.1.14 security row 7: exact HTML.
#[test]
fn compat01_security_7() {
    assert_eq!(
        render("[r](/p)", &RenderOptions::default()),
        "<p><a href=\"/p\">r</a></p>"
    );
}

// Tagged 0.1.14 security row 8: exact HTML.
#[test]
fn compat01_security_8() {
    assert_eq!(
        render(
            "[x]{style=\"background:url(javascript:1)\"}",
            &RenderOptions::default()
        ),
        "<p><span style=\"\">x</span></p>"
    );
}

// Tagged 0.1.14 security row 9: exact HTML.
#[test]
fn compat01_security_9() {
    assert_eq!(
        render(
            "[x]{style=\"@import url(evil.css)\"}",
            &RenderOptions::default()
        ),
        "<p><span style=\"\">x</span></p>"
    );
}

// Tagged 0.1.14 security row 10: exact HTML.
#[test]
fn compat01_security_10() {
    assert_eq!(
        render("[x]{style=\"color:red\"}", &RenderOptions::default()),
        "<p><span style=\"color:red\">x</span></p>"
    );
}
