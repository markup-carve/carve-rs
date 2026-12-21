//! C2-W-069, C2-W-088 (carve-rs#4732): a strong or emphasis whose text starts with its own braced opener keeps the
//! bare form, as carve-js writes it.

use carve::api::{Carve, ParseOptions, WriteOptions};

fn check(source: &str, expected: &str) {
    let carve = Carve::new();
    let options = WriteOptions::default();
    assert_eq!(
        carve
            .format(source, &carve::api::FormatOptions::default())
            .unwrap(),
        expected,
        "{source:?}"
    );
    let tree = carve.parse(source, &ParseOptions::default()).unwrap();
    assert_eq!(
        carve.write(&tree, &options).unwrap(),
        expected,
        "{source:?}"
    );
}

#[test]
fn the_ticket_shapes_stay_bare() {
    for source in [
        "*{*a*\n",
        "/{/a/\n",
        "x *{*a* y\n",
        "*{**\n",
        "/;//{/{//\n",
        "/*{*a*/*} b*/\n",
        "_*x\n/*{*a*/*} b*/\n/*{*a*/*} b*/\n/*b*/\n",
    ] {
        check(source, source);
    }
}

#[test]
fn a_brace_before_the_closer_takes_the_backslash_not_the_braced_form() {
    check("/a\\{/ x/}\n/a\\{/\n", "/a\\{/ x/}\n/a\\{/\n");
    check(
        "/\\_a_\\{t=“/”{.c} b*{t=c/}\n/\\_a_\\{t=“/”{.c} b*{t=c/}\n",
        "/\\_a_\\{t=“/”{.c} b\\*{t=c/}\n/\\_a_\\{t=“/”{.c} b\\*{t=c/}\n",
    );
}
