//! Exact 0.1-to-0.2 HTML compatibility pins audited from tag 0.1.14.
//! Each test asserts the complete rendered output for one literal input.

use carve::{RenderOptions, render};

#[test]
fn compat01_html_c3e1cbd604() {
    assert_eq!(
        render("a ==> b; x != y\n", &RenderOptions::default()),
        "<p>a ⇒ b; x ≠ y</p>"
    );
}

#[test]
fn compat01_html_060508655d() {
    assert_eq!(
        render("-{.c}text", &RenderOptions::default()),
        "<p>-{.c}text</p>"
    );
}

#[test]
fn compat01_html_ccbb60e51d() {
    assert_eq!(render("- ", &RenderOptions::default()), "<p>-</p>");
}

#[test]
fn compat01_html_7e00ee4509() {
    assert_eq!(
        render("- #\n", &RenderOptions::default()),
        "<ul>\n  <li>#</li>\n</ul>"
    );
}

#[test]
fn compat01_html_7bd23cba72() {
    assert_eq!(
        render("- # \n", &RenderOptions::default()),
        "<ul>\n  <li>#</li>\n</ul>"
    );
}

#[test]
fn compat01_html_bcb59eb5e7() {
    assert_eq!(
        render("- #\tH\n", &RenderOptions::default()),
        "<ul>\n  <li>#\tH</li>\n</ul>"
    );
}

#[test]
fn compat01_html_e3cb3de764() {
    assert_eq!(
        render("[[x](y)](z)", &RenderOptions::default()),
        "<p><a href=\"z\">x</a></p>"
    );
}

#[test]
fn compat01_html_dad51bc7f8() {
    assert_eq!(render("abc ", &RenderOptions::default()), "<p>abc</p>");
}

#[test]
fn compat01_html_7fa671854b() {
    assert_eq!(render("abc\t", &RenderOptions::default()), "<p>abc</p>");
}

#[test]
fn compat01_html_3c0bcff9d7() {
    assert_eq!(render("abc  ", &RenderOptions::default()), "<p>abc</p>");
}

#[test]
fn compat01_html_9334a71190() {
    assert_eq!(render("# ", &RenderOptions::default()), "<p>#</p>");
}

#[test]
fn compat01_html_340ce99818() {
    assert_eq!(render("abc", &RenderOptions::default()), "<p>abc</p>");
}

#[test]
fn compat01_html_c808fcf9c9() {
    assert_eq!(
        render("foo\nbar  ", &RenderOptions::default()),
        "<p>foo\nbar</p>"
    );
}

#[test]
fn compat01_html_bbbc1f69fd() {
    assert_eq!(render("a \nb", &RenderOptions::default()), "<p>a\nb</p>");
}

#[test]
fn compat01_html_38e7d9ac6c() {
    assert_eq!(render("a\t\nb", &RenderOptions::default()), "<p>a\nb</p>");
}

#[test]
fn compat01_html_665fa9a938() {
    assert_eq!(render("a\nb", &RenderOptions::default()), "<p>a\nb</p>");
}

#[test]
fn compat01_html_66aed89c1f() {
    assert_eq!(
        render("a\\\nb  ", &RenderOptions::default()),
        "<p>a<br>\nb</p>"
    );
}

#[test]
fn compat01_html_5b2b30010e() {
    assert_eq!(
        render("*strong*", &RenderOptions::default()),
        "<p><strong>strong</strong></p>"
    );
}

#[test]
fn compat01_html_4d256ed13c() {
    assert_eq!(
        render(" |=H|\n |x|\n", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>=H</td></tr>\n    <tr><td>x</td></tr>\n  </tbody>\n</table>"
    );
}

#[test]
fn compat01_html_35a69560f4() {
    assert_eq!(
        render("a\n\n+\n- b", &RenderOptions::default()),
        "<p>a</p>\n<p>+\n- b</p>"
    );
}

#[test]
fn compat01_html_2486e39bde() {
    assert_eq!(render("[^a]: a\n+\n  - b", &RenderOptions::default()), "");
}

#[test]
fn compat01_html_b5b5fdd45e() {
    assert_eq!(render("---\n---\n", &RenderOptions::default()), "");
}

#[test]
fn compat01_html_94ea6bbe72() {
    assert_eq!(
        render("\\<= 5\n", &RenderOptions::default()),
        "<p>&lt;= 5</p>"
    );
}

#[test]
fn compat01_html_4f7b99ffb8() {
    assert_eq!(
        render("\\-> x\n", &RenderOptions::default()),
        "<p>-&gt; x</p>"
    );
}

#[test]
fn compat01_html_e86ec1f094() {
    assert_eq!(
        render("a <= b --> c\n", &RenderOptions::default()),
        "<p>a ≤ b → c</p>"
    );
}

#[test]
fn compat01_html_e2c62697fd() {
    assert_eq!(
        render("[x]{id}", &RenderOptions::default()),
        "<p><span id=\"\">x</span></p>"
    );
}

#[test]
fn compat01_html_cf2ac7a8c4() {
    assert_eq!(
        render("[x]{}{}", &RenderOptions::default()),
        "<p><span>x</span></p>"
    );
}

#[test]
fn compat01_html_23968f6b30() {
    assert_eq!(
        render("*x* {.b}", &RenderOptions::default()),
        "<p><strong>x</strong> {.b}</p>"
    );
}

#[test]
fn compat01_html_4e49be468e() {
    assert_eq!(
        render("\"a /b\" c/ d", &RenderOptions::default()),
        "<p>“a <em>b” c</em> d</p>"
    );
}

#[test]
fn compat01_html_04d357130f() {
    assert_eq!(
        render("\"a\n\n\"b", &RenderOptions::default()),
        "<p>“a</p>\n<p>“b</p>"
    );
}

#[test]
fn compat01_html_cfbc406d59() {
    assert_eq!(
        render("{.x}\nPara\n", &RenderOptions::default()),
        "<p class=\"x\">Para</p>"
    );
}

#[test]
fn compat01_html_299141ac0f() {
    assert_eq!(
        render("para\n- item", &RenderOptions::default()),
        "<p>para\n- item</p>"
    );
}

#[test]
fn compat01_html_cbeeb5543d() {
    assert_eq!(
        render(":rocket:", &RenderOptions::default()),
        "<p>:rocket:</p>"
    );
}

#[test]
fn compat01_html_6da82e8103() {
    assert_eq!(render(":r<:", &RenderOptions::default()), "<p>:r&lt;:</p>");
}

#[test]
fn compat01_html_d2742fd939() {
    assert_eq!(
        render("| a |{}", &RenderOptions::default()),
        "<p>| a |{}</p>"
    );
}

#[test]
fn compat01_html_566de32db0() {
    assert_eq!(
        render("| a |{1bad}", &RenderOptions::default()),
        "<p>| a |{1bad}</p>"
    );
}

#[test]
fn compat01_html_131c648fdc() {
    assert_eq!(render("| a", &RenderOptions::default()), "<p>| a</p>");
}

#[test]
fn compat01_html_751cbd56ba() {
    assert_eq!(
        render("| a | b", &RenderOptions::default()),
        "<p>| a | b</p>"
    );
}

#[test]
fn compat01_html_81e99a87c4() {
    assert_eq!(
        render("para\n| a", &RenderOptions::default()),
        "<p>para\n| a</p>"
    );
}

#[test]
fn compat01_html_d50abaa452() {
    assert_eq!(render("_ _ _", &RenderOptions::default()), "<p>_ _ _</p>");
}

#[test]
fn compat01_html_4f9bf83c6d() {
    assert_eq!(render(" ***", &RenderOptions::default()), "<hr>");
}

#[test]
fn compat01_html_a09ba6d591() {
    assert_eq!(render("\t***", &RenderOptions::default()), "<hr>");
}

#[test]
fn compat01_html_296a0faeac() {
    assert_eq!(render("*** *", &RenderOptions::default()), "<p>*** *</p>");
}

#[test]
fn compat01_html_22cb2588fd() {
    assert_eq!(render("-*-", &RenderOptions::default()), "<p>-*-</p>");
}

#[test]
fn compat01_html_fbe2f3f0eb() {
    assert_eq!(
        render("- x", &RenderOptions::default()),
        "<ul>\n  <li>x</li>\n</ul>"
    );
}

#[test]
fn compat01_html_5f5a969231() {
    assert_eq!(render("**", &RenderOptions::default()), "<p>**</p>");
}

#[test]
fn compat01_html_16ceb3f0f1() {
    assert_eq!(render("_", &RenderOptions::default()), "<p>_</p>");
}

#[test]
fn compat01_html_482d5e960e() {
    assert_eq!(
        render("para\n***", &RenderOptions::default()),
        "<p>para</p>\n<hr>"
    );
}
