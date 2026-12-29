//! carve#8963: a delimiter behind a bare mention, tag or abbreviation stands behind the last character of the name
//! (C2-I-047). It cannot open there, so it is no potential opener of a reported kind (C2-W-088).

use carve::api::{Carve, FormatOptions};

/// Each source is canonical, so `fmt` returns it unchanged.
fn keeps(source: &str) {
    let written = Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap();
    assert_eq!(written, source);
}

#[test]
fn the_ticket_input_takes_no_extra_backslash() {
    keeps(concat!(
        "g[^f][[w]]{,s,}{,s,}[s]{#i}\n",
        "1. @u*b*#tag{.c}![i](u)[^f]`c`\\*{.c}\n",
        "2. {.c}\\*^[note]x<https://a.b>^[note]\n",
    ));
}

#[test]
fn a_delimiter_behind_a_name_stays_bare() {
    for source in [
        "@u*b* \\*d*\n",
        "#u/b/ \\/d/\n",
        "HTML*b* \\*d*\n\n*[HTML]: x\n",
    ] {
        keeps(source);
    }
}

#[test]
fn a_delimiter_that_can_open_still_takes_its_backslash() {
    for source in [
        "@u \\*b* \\*d*\n",
        "[s](u)\\*b* \\*d*\n",
        "@u{.c}\\*b* \\*d*\n",
    ] {
        keeps(source);
    }
}
