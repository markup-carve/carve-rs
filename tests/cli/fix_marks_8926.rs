//! C2-I-047, C2-I-048, C2-I-055: a fix that writes a bare `*` or `/` braces it where the mark would not open or close
//! (carve#8926), and a `+` bullet that stays does not keep the others from their fix (carve#8929).
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

/// The fixed text and standard error.
fn fix(input: &str, rules: &str) -> (String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["fix", "--rules", rules, "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// `fixes` and `left` are the findings of `rule` that a run fixed and that it reports again.
#[track_caller]
fn check(rule: &str, source: &str, expected: &str, fixes: usize, left: usize) {
    let rules = format!("{{\"{rule}\":\"on\"}}");
    let (output, errors) = fix(source, &rules);
    assert_eq!(output, expected, "{source:?}\n{errors}");
    let count = errors
        .split_once(&format!("{rule} "))
        .filter(|_| errors.contains("fixed "))
        .and_then(|(_, rest)| {
            rest.split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()
        });
    assert_eq!(count.unwrap_or(0), fixes, "{source:?}\n{errors}");
    let reported = ["warning", "hint", "error"]
        .iter()
        .map(|severity| errors.matches(&format!(": {severity} {rule}")).count());
    assert_eq!(reported.sum::<usize>(), left, "{source:?}\n{errors}");
    assert_eq!(
        fix(expected, &rules).0,
        expected,
        "a second run changes nothing"
    );
}

const STRONG: &str = "markdown-strong-double-star";
const EMPHASIS: &str = "djot-emphasis-underscore";
const BULLETS: &str = "djot-plus-bullet";

#[test]
fn double_stars_beside_a_word_become_the_braced_form() {
    for (source, expected, fixes, left) in [
        ("**car**s and **bus**\n", "{*car*}s and *bus*\n", 2, 0),
        ("foo**bar**baz\n", "foo{*bar*}baz\n", 1, 0),
        ("foo**bar** baz\n", "foo{*bar*} baz\n", 1, 0),
        ("foo **bar**baz\n", "foo {*bar*}baz\n", 1, 0),
        ("1**2**3\n", "1{*2*}3\n", 1, 0),
        ("é**x**é 日**本**語\n", "é{*x*}é 日{*本*}語\n", 2, 0),
        (
            "\u{1d400}**x** **y**\u{1d400}\n",
            "\u{1d400}{*x*} {*y*}\u{1d400}\n",
            2,
            0,
        ),
        ("**a** foo**b**c **d**\n", "*a* foo{*b*}c *d*\n", 3, 0),
        (
            "x**a** **b** y**c**z **d**\n**e**\n",
            "x{*a*} *b* y{*c*}z *d*\n*e*\n",
            5,
            0,
        ),
        ("x**a**{.b} **c**{.d}\n", "x{*a*}{.b} *c*{.d}\n", 2, 0),
        ("foo**a ~~b~~**c\n", "foo{*a {~b~}*}c\n", 1, 0),
        ("~~x**b**y~~ **c**\n", "{~x{*b*}y~} *c*\n", 2, 0),
        ("(**a**) -**b**- _**c**_\n", "(*a*) -*b*- _*c*_\n", 3, 0),
        ("~~a~~**b**~~c~~\n", "{~a~}*b*{~c~}\n", 1, 0),
        ("`x`**a**`y`\n", "`x`*a*`y`\n", 1, 0),
        (
            "- a**b**c\n- **d**\n\n> e**f**\n> **g**\n\n| h**i** | **j** |\n",
            "- a{*b*}c\n- *d*\n\n> e{*f*}\n> *g*\n\n| h{*i*} | *j* |\n",
            6,
            0,
        ),
        ("*x y-**(b)** **c**\n", "*x y-{*(b)*} *c*\n", 2, 0),
        ("**\u{301}a** **b**\n", "**\u{301}a** *b*\n", 1, 1),
        ("x**\u{301}a**y z**b**\n", "x**\u{301}a**y z{*b*}\n", 1, 1),
        ("foo~~bar~~baz\n", "foo{~bar~}baz\n", 0, 0),
    ] {
        check(STRONG, source, expected, fixes, left);
    }
}

#[test]
fn many_spans_are_fixed() {
    let many = |text: &str| text.repeat(300);
    check(
        STRONG,
        &many("a**b**c **d**\n\n"),
        &many("a{*b*}c *d*\n\n"),
        600,
        0,
    );
    check(
        STRONG,
        &format!("*x{} **c**\n", many(" -**(b)**")),
        &format!("*x{} *c*\n", many(" -{*(b)*}")),
        301,
        0,
    );
    check(
        STRONG,
        &many("**\u{301}a** x**b**\n\n"),
        &many("**\u{301}a** x{*b*}\n\n"),
        300,
        300,
    );
}

/// C2-I-118: at the depth cap a mark opens nothing, so the pair stays and is reported.
#[test]
fn a_pair_at_the_depth_cap_stays() {
    for (open, close) in [("{+", "+}"), ("[", "]{.x}"), ("{+\n", "+}")] {
        for (depth, fixed) in [(198, true), (199, true), (200, false), (230, false)] {
            let nest =
                |inner: &str| format!("{}{inner}{}\n", open.repeat(depth), close.repeat(depth));
            for (pair, span) in [
                (" x**y**z ", " x{*y*}z "),
                (" **y** ", " *y* "),
                (" **a** x **y** ", " *a* x *y* "),
            ] {
                let pairs = pair.matches("**").count() / 2;
                let (expected, fixes, left) = if fixed {
                    (span, pairs, 0)
                } else {
                    (pair, 0, pairs)
                };
                check(STRONG, &nest(pair), &nest(expected), fixes, left);
            }
        }
    }
    for (between, fixed) in [
        ("", true),
        (" \t", true),
        ("\r", true),
        ("\u{a0}", false),
        ("\u{c}", false),
    ] {
        let source = format!("{}\n{between}\na**b**c\n", "{+".repeat(200));
        let expected = if fixed {
            source.replace("**b**", "{*b*}")
        } else {
            source.clone()
        };
        check(
            STRONG,
            &source,
            &expected,
            usize::from(fixed),
            usize::from(!fixed),
        );
    }
}

/// A title of a code block holds no spans, so a braced form there would be text.
#[test]
fn a_fence_title_keeps_the_bare_mark() {
    for (source, expected) in [
        (
            "``` js \"a**t**b\"\nx\n```\n\na**b**c\n",
            "``` js \"a*t*b\"\nx\n```\n\na{*b*}c\n",
        ),
        (
            "``` js \"é **t**\"\n**c**\n```\n\n**b**\n",
            "``` js \"é *t*\"\n**c**\n```\n\n*b*\n",
        ),
    ] {
        check(STRONG, source, expected, 2, 0);
    }
}

#[test]
fn underscores_become_slashes_that_open_and_close() {
    for (source, expected, fixes, left) in [
        ("/_a_/ _b_\n", "/{/a/}/ /b/\n", 2, 0),
        ("_\u{301}a_ _b_\n", "_\u{301}a_ /b/\n", 1, 1),
    ] {
        check(EMPHASIS, source, expected, fixes, left);
    }
}

#[test]
fn a_span_ends_where_the_fix_closed_it() {
    for (source, expected) in [
        (
            "_src/_**lib/util**s path/\n",
            "{/src//}{*lib/util*}s path/\n",
        ),
        ("_a/_{*b*} c/{.x}\n", "{/a//}{*b*} c/{.x}\n"),
        ("_a b/_{.x}{#i} c/\n", "{/a b//}{.x}{#i} c/\n"),
        ("_a b_{.x}{#i} c/\n", "/a b/{.x}{#i} c/\n"),
        ("_a/ b_\n", "{/a/ b/}\n"),
        ("_a b/ c_ d/\n", "{/a b/ c/} d/\n"),
    ] {
        check(EMPHASIS, source, expected, 1, 0);
    }
}

#[test]
fn a_bullet_that_stays_keeps_no_other_list_from_its_fix() {
    for (source, expected, fixes, left) in [
        ("text\n+ a\n\n+ b\n", "text\n+ a\n\n- b\n", 1, 1),
        ("+ a\n+ b\n\ntext\n+ c\n", "- a\n- b\n\ntext\n+ c\n", 2, 1),
        (
            "+ a\n\ntext\n+ b\n\n+ c\n",
            "- a\n\ntext\n+ b\n\n- c\n",
            2,
            1,
        ),
        ("> text\n> + a\n\n+ b\n", "> text\n> + a\n\n- b\n", 1, 1),
        (
            "text\n+ a\n\n+ b\n  + c\n",
            "text\n+ a\n\n- b\n  - c\n",
            2,
            1,
        ),
        (
            "text\n+ a\n\ntext\n+ b\n\n+ c\n",
            "text\n+ a\n\ntext\n+ b\n\n- c\n",
            1,
            2,
        ),
        (
            "text\n+ a\n\n  + b\n+ c\n",
            "text\n+ a\n\n  - b\n- c\n",
            2,
            1,
        ),
        ("**x**\n+ a\n\n+ **b**\n", "*x*\n+ a\n\n- *b*\n", 1, 1),
        (
            "*[HTML]: Hy\n\n~~a~~HTML~~s~~.\n+ a\n\n+ b\n",
            "*[HTML]: Hy\n\n~~a~~HTML~~s~~.\n+ a\n\n- b\n",
            1,
            1,
        ),
        ("text\n+ a\n+ b\n", "text\n+ a\n+ b\n", 0, 2),
        (
            "+ good\n\nparagraph\n+ bad\n",
            "- good\n\nparagraph\n+ bad\n",
            1,
            1,
        ),
    ] {
        check(BULLETS, source, expected, fixes, left);
    }
}
