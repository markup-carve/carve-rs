//! Complete HTML and formatted-source pins for preserved underscore attributes.
use carve::api::{Carve, FormatOptions};
use carve::{RenderOptions, render};

fn check(source: &str, expected_html: &str, expected_fmt: &str) {
    assert_eq!(render(source, &RenderOptions::default()), expected_html);
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("fmt");
    assert_eq!(formatted, expected_fmt);
    assert_eq!(render(&formatted, &RenderOptions::default()), expected_html);
}

// Tagged 0.1.14 underscore-attribute row 0: exact HTML and writer target.
#[test]
fn compat01_boolean_0() {
    check("{_x_}\n", "<p><u>x</u></p>", "{_x_}\n");
}

// Tagged 0.1.14 underscore-attribute row 1: exact HTML and writer target.
#[test]
fn compat01_boolean_1() {
    check("{_x_}\npara\n", "<p><u>x</u>\npara</p>", "{_x_}\npara\n");
}

// Tagged 0.1.14 underscore-attribute row 2: exact HTML and writer target.
#[test]
fn compat01_boolean_2() {
    check("{_x_} y\n", "<p><u>x</u> y</p>", "{_x_} y\n");
}

// Tagged 0.1.14 underscore-attribute row 3: exact HTML and writer target.
#[test]
fn compat01_boolean_3() {
    check("y {_x_}\n", "<p>y <u>x</u></p>", "y {_x_}\n");
}

// Tagged 0.1.14 underscore-attribute row 4: exact HTML and writer target.
#[test]
fn compat01_boolean_4() {
    check("{_foo}\npara\n", "<p>{_foo}\npara</p>", "\\{_foo}\npara\n");
}

// Tagged 0.1.14 underscore-attribute row 5: exact HTML and writer target.
#[test]
fn compat01_boolean_5() {
    check("[x]{_u}\n", "<p>[x]{_u}</p>", "[x]{_u}\n");
}

// Tagged 0.1.14 underscore-attribute row 6: exact HTML and writer target.
#[test]
fn compat01_boolean_6() {
    check(
        "{#_id ._c _k=1 _=\"on click\"}\npara\n",
        "<p id=\"_id\" class=\"_c\" _k=\"1\" _=\"on click\">para</p>",
        "{#_id ._c _k=1 _=\"on click\"}\npara\n",
    );
}

// Tagged 0.1.14 underscore-attribute row 7: exact HTML and writer target.
#[test]
fn compat01_boolean_7() {
    check(
        "[x]{#_u}\n",
        "<p><span id=\"_u\">x</span></p>",
        "[x]{#_u}\n",
    );
}

// Tagged 0.1.14 underscore-attribute row 8: exact HTML and writer target.
#[test]
fn compat01_boolean_8() {
    check(
        "[x]{._u}\n",
        "<p><span class=\"_u\">x</span></p>",
        "[x]{._u}\n",
    );
}

// Tagged 0.1.14 underscore-attribute row 9: exact HTML and writer target.
#[test]
fn compat01_boolean_9() {
    check(
        "[x]{_u=1}\n",
        "<p><span _u=\"1\">x</span></p>",
        "[x]{_u=1}\n",
    );
}

// Tagged 0.1.14 underscore-attribute row 10: exact HTML and writer target.
#[test]
fn compat01_boolean_10() {
    check(
        "{disabled}\npara\n",
        "<p disabled=\"\">para</p>",
        "{disabled}\npara\n",
    );
}

// Tagged 0.1.14 underscore-attribute row 11: exact HTML and writer target.
#[test]
fn compat01_boolean_11() {
    check("[x]{kbd}\n", "<p><kbd>x</kbd></p>", "[x]{kbd}\n");
}

// Tagged 0.1.14 underscore-attribute row 12: exact HTML and writer target.
#[test]
fn compat01_boolean_12() {
    check(
        "[x]{_u=\"\"}\n",
        "<p><span _u=\"\">x</span></p>",
        "[x]{_u=\"\"}\n",
    );
}

// Tagged 0.1.14 underscore-attribute row 13: exact HTML and writer target.
#[test]
fn compat01_boolean_13() {
    check("[x]{kbd=\"\"}\n", "<p><kbd>x</kbd></p>", "[x]{kbd}\n");
}
