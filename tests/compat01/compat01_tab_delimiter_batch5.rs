//! Complete HTML pins for preserved bare-delimiter tab assertions.
use carve::{RenderOptions, render};

// Tagged 0.1.14 tab row 0: complete HTML preserved.
#[test]
fn compat01_tab_0() {
    assert_eq!(
        render("a /\tx/ b\n", &RenderOptions::default()),
        "<p>a /\tx/ b</p>"
    );
}

// Tagged 0.1.14 tab row 1: complete HTML preserved.
#[test]
fn compat01_tab_1() {
    assert_eq!(
        render("a *\tx* b\n", &RenderOptions::default()),
        "<p>a *\tx* b</p>"
    );
}

// Tagged 0.1.14 tab row 2: complete HTML preserved.
#[test]
fn compat01_tab_2() {
    assert_eq!(
        render("a _\tx_ b\n", &RenderOptions::default()),
        "<p>a _\tx_ b</p>"
    );
}

// Tagged 0.1.14 tab row 3: complete HTML preserved.
#[test]
fn compat01_tab_3() {
    assert_eq!(
        render("a ~\tx~ b\n", &RenderOptions::default()),
        "<p>a ~\tx~ b</p>"
    );
}

// Tagged 0.1.14 tab row 4: complete HTML preserved.
#[test]
fn compat01_tab_4() {
    assert_eq!(
        render("a =\tx= b\n", &RenderOptions::default()),
        "<p>a =\tx= b</p>"
    );
}

// Tagged 0.1.14 tab row 5: complete HTML preserved.
#[test]
fn compat01_tab_5() {
    assert_eq!(
        render("a /x\t/ b\n", &RenderOptions::default()),
        "<p>a /x\t/ b</p>"
    );
}

// Tagged 0.1.14 tab row 6: complete HTML preserved.
#[test]
fn compat01_tab_6() {
    assert_eq!(
        render("a *x\t* b\n", &RenderOptions::default()),
        "<p>a *x\t* b</p>"
    );
}

// Tagged 0.1.14 tab row 7: complete HTML preserved.
#[test]
fn compat01_tab_7() {
    assert_eq!(
        render("a _x\t_ b\n", &RenderOptions::default()),
        "<p>a _x\t_ b</p>"
    );
}

// Tagged 0.1.14 tab row 8: complete HTML preserved.
#[test]
fn compat01_tab_8() {
    assert_eq!(
        render("a ~x\t~ b\n", &RenderOptions::default()),
        "<p>a ~x\t~ b</p>"
    );
}

// Tagged 0.1.14 tab row 9: complete HTML preserved.
#[test]
fn compat01_tab_9() {
    assert_eq!(
        render("a =x\t= b\n", &RenderOptions::default()),
        "<p>a =x\t= b</p>"
    );
}

// Tagged 0.1.14 tab row 11: complete HTML preserved.
#[test]
fn compat01_tab_11() {
    assert_eq!(
        render("a {/\tx/} b\n", &RenderOptions::default()),
        "<p>a <em>\tx</em> b</p>"
    );
}

// Tagged 0.1.14 tab row 12: complete HTML preserved.
#[test]
fn compat01_tab_12() {
    assert_eq!(
        render("a {*x\t*} b\n", &RenderOptions::default()),
        "<p>a <strong>x\t</strong> b</p>"
    );
}

// Tagged 0.1.14 tab row 13: complete HTML preserved.
#[test]
fn compat01_tab_13() {
    assert_eq!(
        render("a / x/ b\n", &RenderOptions::default()),
        "<p>a / x/ b</p>"
    );
}

// Tagged 0.1.14 tab row 14: complete HTML preserved.
#[test]
fn compat01_tab_14() {
    assert_eq!(
        render("a /x / b\n", &RenderOptions::default()),
        "<p>a /x / b</p>"
    );
}

// Tagged 0.1.14 tab row 15: complete HTML preserved.
#[test]
fn compat01_tab_15() {
    assert_eq!(
        render("a /x/ b\n", &RenderOptions::default()),
        "<p>a <em>x</em> b</p>"
    );
}
