//! carve#8963: a delimiter behind a bare mention, tag or abbreviation stands behind the last character of the name
//! (C2-I-047). It cannot open there, so it is no potential opener of a reported kind (C2-W-088).

use carve::api::{Carve, FormatOptions, TreeReadOptions, WriteOptions, decode_tree};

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
        "@u[HTML*b* \\*d*](u)\n\n*[HTML]: x\n",
        "x<https://a.b>HTML*b* \\*d*\n\n*[HTML]: x\n",
        "w`c`HTML*b* \\*d*\n\n*[HTML]: x\n",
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

/// The text `*`, the inline nodes `middle` and the text `*-` are written as `expected`, with `losses` reports.
/// A name in `middle` does not read back as itself, so the writer adds no backslash behind it.
fn writes(middle: &str, expected: &str, losses: usize) {
    keeps(&written(middle, expected, losses));
}

fn written(middle: &str, expected: &str, losses: usize) -> String {
    let source = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"abbreviation_def","key":"HTML","expansion":"x","namespace":"abbr"}},{{"type":"paragraph","children":[{{"type":"text","value":"*"}},{middle},{{"type":"text","value":"*-"}}]}}]}}"#
    );
    let tree = decode_tree(&source, &TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let expected = format!("*[HTML]: x\n\n{expected}\n");
    assert_eq!(written.source, expected);
    assert_eq!(written.diagnostics.len(), losses, "losses in {expected:?}");
    expected
}

const MENTION: &str = r#"{"type":"mention","kind":"user","target":"u"}"#;
const TAG: &str = r#"{"type":"tag","name":"t"}"#;
const ABBREVIATION: &str =
    r#"{"type":"abbreviation","key":"HTML","expansion":"x","namespace":"abbr"}"#;

#[test]
fn a_name_that_does_not_read_back_adds_no_backslash() {
    writes(&format!("{MENTION},{TAG}"), r"\*@u#t*-", 1);
    writes(&format!("{TAG},{TAG},{TAG}"), r"\*#t#t#t*-", 2);
    writes(r#"{"type":"tag","name":"a/b"}"#, r"\*#a/b*-", 2);
}

/// C2-I-099: an element edge is no word boundary, so `HTML` behind `{*w*}` is no abbreviation.
#[test]
fn an_abbreviation_behind_a_word_character_is_no_name() {
    let strong = r#"{"type":"strong","children":[{"type":"text","value":"w"}]}"#;
    writes(&format!("{strong},{ABBREVIATION}"), r"\*{*w*}HTML*-", 1);
    writes(&format!("{TAG},{TAG},{ABBREVIATION}"), r"\*#t#tHTML*-", 2);
}

/// C2-I-036: the attributes of a mention are left out, so the name stands bare and takes in the word behind it.
#[test]
fn a_mention_with_attributes_is_written_as_a_bare_name() {
    let mention = r#"{"type":"mention","kind":"user","target":"u","attrs":{"classes":["c"]}}"#;
    writes(&format!("{mention},{ABBREVIATION}"), r"\*@uHTML*-", 3);
    writes(&format!("{MENTION},{ABBREVIATION}"), r"\*@uHTML*-", 2);
}

#[test]
fn a_braced_comment_does_not_part_a_name_from_a_word() {
    let comment = r#"{"type":"comment","form":"braced","value":"c"}"#;
    let word = r#"{"type":"text","value":"w"}"#;
    writes(&format!("{word},{comment},{MENTION}"), r"\*w{% c %}@u*-", 1);
    writes(&format!("{TAG},{comment},{TAG}"), r"\*#t{% c %}#t*-", 1);
}

#[test]
fn an_empty_element_is_no_word_boundary() {
    let word = r#"{"type":"text","value":"w"}"#;
    let span = r#"{"type":"span","attrs":{"classes":["a"]},"children":[]}"#;
    let link = r#"{"type":"link","href":"u","children":[]}"#;
    writes(
        &format!("{word},{span},{ABBREVIATION}"),
        r"\*w[]{.a}HTML*-",
        1,
    );
    writes(
        &format!("{word},{link},{ABBREVIATION}"),
        r"\*w[](u)HTML*-",
        1,
    );
}

/// C2-W-117: a pair without content is left out, so the name behind it stands glued to what is before the pair.
#[test]
fn a_pair_that_writes_nothing_parts_no_name_from_a_word() {
    let word = r#"{"type":"text","value":"w"}"#;
    let strong = r#"{"type":"strong","children":[]}"#;
    let nested = r#"{"type":"strong","children":[{"type":"emphasis","children":[{"type":"text","value":""}]}]}"#;
    for pair in [strong, nested] {
        writes(&format!("{word},{pair},{MENTION}"), r"\*w@u*-", 2);
        writes(&format!("{MENTION},{pair},{TAG}"), r"\*@u#t*-", 2);
        writes(
            &format!("{MENTION},{pair},{ABBREVIATION}"),
            r"\*@uHTML*-",
            3,
        );
    }
}

#[test]
fn a_name_behind_a_lost_name_keeps_its_reports() {
    let text = r#"{"type":"text","value":"/x/"}"#;
    written(
        &format!("{MENTION},{ABBREVIATION},{text},{ABBREVIATION}"),
        r"\*@uHTML\/x/HTML*-",
        2,
    );
}

#[test]
fn a_name_behind_a_wrapper_without_a_spelling_keeps_its_reports() {
    let ruby = r#"{"type":"ruby","pairs":[]}"#;
    written(
        &format!("{MENTION},{ruby},{ABBREVIATION}"),
        r"\*@uHTML*-",
        3,
    );
}
