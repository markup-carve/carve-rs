//! Complete HTML outputs for preserved 0.1.14 inline matrix rows.
use carve::{RenderOptions, render};

// inline row 1
#[test]
fn compat01_bare_span_1() {
    assert_eq!(
        render("*x /*y*b*/\n", &RenderOptions::default()),
        "<p>*x <em>*y*b*</em></p>"
    );
}

// inline row 5
#[test]
fn compat01_bare_span_5() {
    assert_eq!(
        render("*a*b* *c*\n", &RenderOptions::default()),
        "<p>*a*b* <strong>c</strong></p>"
    );
}

// inline row 6
#[test]
fn compat01_bare_span_6() {
    assert_eq!(
        render("/a/b *c/ d*\n", &RenderOptions::default()),
        "<p>/a/b <strong>c/ d</strong></p>"
    );
}

// inline row 11
#[test]
fn compat01_bare_span_11() {
    assert_eq!(
        render("_x y a_b _c._(e)__\n", &RenderOptions::default()),
        "<p>_x y a_b _c._(e)__</p>"
    );
}

// inline row 12
#[test]
fn compat01_bare_span_12() {
    assert_eq!(
        render("- .*xb*x/*}*/x~\n", &RenderOptions::default()),
        "<ul>\n  <li>.*xb*x/*}*/x~</li>\n</ul>"
    );
}

// inline row 13
#[test]
fn compat01_bare_span_13() {
    assert_eq!(
        render("*x a*b z* *c*\n", &RenderOptions::default()),
        "<p>*x a*b z* <strong>c</strong></p>"
    );
}

// inline row 14
#[test]
fn compat01_bare_span_14() {
    assert_eq!(
        render("/my/var/\n", &RenderOptions::default()),
        "<p>/my/var/</p>"
    );
}

// inline row 15
#[test]
fn compat01_bare_span_15() {
    assert_eq!(
        render("_my_var_\n", &RenderOptions::default()),
        "<p>_my_var_</p>"
    );
}

// inline row 16
#[test]
fn compat01_bare_span_16() {
    assert_eq!(
        render("*my*var*\n", &RenderOptions::default()),
        "<p>*my*var*</p>"
    );
}

// inline row 17
#[test]
fn compat01_bare_span_17() {
    assert_eq!(
        render("~my~var~\n", &RenderOptions::default()),
        "<p>~my~var~</p>"
    );
}

// inline row 18
#[test]
fn compat01_bare_span_18() {
    assert_eq!(
        render("=my=var=\n", &RenderOptions::default()),
        "<p>=my=var=</p>"
    );
}

// inline row 19
#[test]
fn compat01_bare_span_19() {
    assert_eq!(
        render("{/my/var/}\n", &RenderOptions::default()),
        "<p><em>my/var</em></p>"
    );
}

// inline row 20
#[test]
fn compat01_bare_span_20() {
    assert_eq!(
        render("/etc/\n", &RenderOptions::default()),
        "<p><em>etc</em></p>"
    );
}

// inline row 22
#[test]
fn compat01_bare_span_22() {
    assert_eq!(
        render(
            "see /usr/local/ and the /api/v1/ route\n",
            &RenderOptions::default()
        ),
        "<p>see /usr/local/ and the /api/v1/ route</p>"
    );
}

// inline row 24
#[test]
fn compat01_bare_span_24() {
    assert_eq!(
        render("/x `a/b` y/\n", &RenderOptions::default()),
        "<p><em>x <code>a/b</code> y</em></p>"
    );
}

// inline row 25
#[test]
fn compat01_bare_span_25() {
    assert_eq!(
        render("/a\\/b/\n", &RenderOptions::default()),
        "<p><em>a/b</em></p>"
    );
}

// inline row 27
#[test]
fn compat01_bare_span_27() {
    assert_eq!(
        render("*@a*b*\n", &RenderOptions::default()),
        "<p>*<span class=\"mention\"><strong>@a</strong></span>*b*</p>"
    );
}

// inline row 28
#[test]
fn compat01_bare_span_28() {
    assert_eq!(
        render("/#a/b/\n", &RenderOptions::default()),
        "<p>/<span class=\"tag\"><strong>#a</strong></span>/b/</p>"
    );
}

// inline row 31
#[test]
fn compat01_bare_span_31() {
    assert_eq!(
        render("*x #a*b y*\n", &RenderOptions::default()),
        "<p>*x <span class=\"tag\"><strong>#a</strong></span>*b y*</p>"
    );
}

// inline row 34
#[test]
fn compat01_bare_span_34() {
    assert_eq!(
        render("/a{=b/c=}d/\n", &RenderOptions::default()),
        "<p><em>a<mark>b/c</mark>d</em></p>"
    );
}

// inline row 37
#[test]
fn compat01_bare_span_37() {
    assert_eq!(render("=a=b=\n", &RenderOptions::default()), "<p>=a=b=</p>");
}

// inline row 38
#[test]
fn compat01_bare_span_38() {
    assert_eq!(
        render("~a~b~ c\n", &RenderOptions::default()),
        "<p>~a~b~ c</p>"
    );
}

// inline row 39
#[test]
fn compat01_bare_span_39() {
    assert_eq!(render("_a_é_\n", &RenderOptions::default()), "<p>_a_é_</p>");
}

// inline row 40
#[test]
fn compat01_bare_span_40() {
    assert_eq!(render("_1_2_\n", &RenderOptions::default()), "<p>_1_2_</p>");
}

// inline row 42
#[test]
fn compat01_bare_span_42() {
    assert_eq!(
        render("/a/e\u{301}/\n", &RenderOptions::default()),
        "<p>/a/e\u{301}/</p>"
    );
}

// inline row 43
#[test]
fn compat01_bare_span_43() {
    assert_eq!(
        render("_x a_b @c_d y_\n", &RenderOptions::default()),
        "<p>_x a_b <span class=\"mention\"><strong>@c_d</strong></span> y_</p>"
    );
}
