//! carve-rs#6189, #6190 and #6191: the order of the repairs behind a text note (C2-W-088, C2-W-125), the key of an
//! image with a percent pair in its alt, and the authored lines of a footnote (C2-W-088).

use carve::api::{Carve, FormatOptions, ParseOptions, WriteOptions};

fn fmt(source: &str) -> (String, Vec<String>) {
    let written = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .expect("a format");
    let lost = written
        .diagnostics
        .iter()
        .filter(|entry| entry.channel == "render-loss")
        .filter_map(|entry| entry.path.clone())
        .collect();
    (written.source, lost)
}

fn check(source: &str, expected: &str) {
    assert_eq!(
        fmt(source),
        (expected.to_string(), Vec::new()),
        "{source:?}"
    );
    assert_eq!(fmt(expected).0, expected, "second format of {source:?}");
}

#[test]
fn brackets_behind_a_text_note_take_no_needless_backslash() {
    for source in [
        "^[^[\\][x][^][]\n",
        "^[\\[[^[]][]-[]\n",
        "^[\\][\\^b]()[\\^\\\n][x]\n",
        "^[ [x]^[x].c}[x] \\]} [^a[(@x)]][].\n",
    ] {
        check(source, source);
    }
}

#[test]
fn a_colon_before_a_text_note_takes_the_backslash() {
    check(
        ":^[[ [x]][k %% b]\n\\{#id}\n\\:::\n",
        "\\:^[[ [x]][k %% b]\n\\{#id}\n\\:::\n",
    );
}

#[test]
fn a_line_of_colons_behind_a_text_note_stays_bare() {
    check(
        "/[^\n\\:::/[^\\]\n\\{#id}^[%%%%\n",
        "/\\[^\n:::/\\[^]\n\\{#id}^\\[%%%%\n",
    );
}

#[test]
fn a_caret_before_a_text_note_with_an_early_closer_takes_the_backslash() {
    check("^ ^[\\][^[{]][]\n", "\\^ ^[\\][^[{]][]\n");
}

#[test]
fn a_caret_label_behind_an_early_closer_keeps_its_backslash() {
    let (source, lost) = fmt("^[a\\][\\^b](u)[\\^][x][^][]\r");
    assert_eq!(source, "^[a\\][\\^b](u)[\\^][x][^][]\r\n");
    assert_eq!(lost, ["/children/0/children/4/value"]);
}

#[test]
fn unpaired_brackets_behind_an_early_closer_keep_their_backslashes() {
    let source = "^[a\\][^](u)[x\\]\\]\\[y]{.c}\r";
    assert_eq!(
        fmt(source),
        (
            format!("{source}\n"),
            vec!["/children/0/children/3/value".to_string()]
        )
    );
}

#[test]
fn an_image_with_a_percent_pair_keeps_its_key() {
    let (source, lost) = fmt("![ %%^[[^][^][]\r");
    assert_eq!(source, "![ %%^[[^][^][]\r\n");
    assert!(!lost.iter().any(|path| path.ends_with("/key")), "{lost:?}");
}

#[test]
fn a_footnote_paragraph_keeps_its_authored_lines() {
    check("[^f]: *_e_\n- */\n}\\*\n", "[^f]: *_e_\n- */\n}\\*\n");
    let nested = "[^f]: {^s^}[l](u){=m=}\n=== ^[note]\\*[[w]] [l](u)word\n$`m`--<https://a.b>{.c}[l](u) [s]{#i}\nterm\n:  $`m`_e_--%% c %%word\n- {.c}--/i/\\**b*{.c}/i/\n- [s]{#i}[s]{#i}*b*\\*[^f]\n";
    let list = "  - %% c %%x`c`![i](u)\n";
    check(&format!("{nested}{list}"), &format!("{nested}\n{list}"));
}

/// Without a source the authored fallback hides nothing.
#[test]
fn a_parsed_tree_behind_a_text_note_is_written_back_unchanged() {
    for source in [
        "^[\\][^][]\\^[\\]]{}\n",
        "^[[^][]\\{^[note]\n",
        "^[[\\^](u)[^][]\n",
        "^[\\{^[]{#id}`c`\n:n[a]--[]\n",
        "`c`\n@u{{.c}\\{^[]^[\n",
    ] {
        let tree = Carve::new()
            .parse(source, &ParseOptions::default())
            .expect("a parse");
        let written = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("a write");
        assert_eq!(written.source, source);
        assert!(written.diagnostics.is_empty(), "{source:?}");
    }
}

/// The rows lose a link here, so the candidate steps repair the group once more.
#[test]
fn a_link_the_repair_rows_lose_beside_a_text_note_is_kept() {
    for (source, expected) in [
        (
            "^[a\\] [^][] ^[x [^](u) [^a[b]]\n",
            "^[a\\] [^][] ^[x [\\^](u) [^a[b]\\]\n",
        ),
        (
            "{^[a]\\[^[\\] [\\^a](u) [^][]\n",
            "\\{^[a\\]\\[^[] [^a](u) [^][]\n",
        ),
    ] {
        let tree = Carve::new()
            .parse(source, &ParseOptions::default())
            .expect("a parse");
        let written = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("a write");
        assert_eq!(written.source, expected);
        assert!(written.diagnostics.is_empty(), "{source:?}");
    }
}

/// Only case eight changes the spelling here, and the candidate steps still repair the group.
#[test]
fn a_link_case_eight_loses_behind_a_text_note_is_kept() {
    let source = "^[[^[^[]][]^[\\][\\^a](u)\\^[a]\n";
    let tree = Carve::new()
        .parse(source, &ParseOptions::default())
        .expect("a parse");
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("a write");
    assert_eq!(written.source, "^[[^[^[]][]^\\[\\][\\^a](u)^\\[a\\]\n");
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
}

/// The bare CR is lost in every spelling, so the counts of the losses tie.
#[test]
fn a_collapsed_link_beside_an_unavoidable_loss_is_kept() {
    let (source, lost) = fmt("^[\\][^[x]][]\r");
    assert_eq!(source, "^[\\][^[x]][]\r\n");
    assert_eq!(lost.len(), 1, "{lost:?}");
}
