//! carve-rs#5747: every footnote definition the input wrote is assessed, and a
//! repeated label the import drops degrades each of its definitions, as carve-js does.

use carve::api::{Carve, ImportFormat, ImportOptions};

fn assessed(input: &str) -> (String, Vec<(String, usize, String)>) {
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("import");
    let found = imported
        .diagnostics
        .iter()
        .filter_map(|e| {
            let a = e.assessment.as_ref()?;
            Some((
                e.code.to_string(),
                a.source_line,
                a.fidelity.as_str().to_owned(),
            ))
        })
        .collect();
    (imported.source, found)
}

fn rows(expected: &[(&str, usize, &str)]) -> Vec<(String, usize, String)> {
    expected
        .iter()
        .map(|&(code, line, fidelity)| (code.to_owned(), line, fidelity.to_owned()))
        .collect()
}

#[test]
fn a_repeated_definition_is_assessed_and_degraded() {
    let (source, found) = assessed("[^n]\n\n[^n]: a\n\n[^n]: b\n");
    assert_eq!(source, "[^n]\n\n[^n]: a\n");
    assert_eq!(
        found,
        rows(&[
            ("markdown-paragraph", 1, "preserved"),
            ("markdown-gfm-footnote-call", 1, "preserved"),
            ("markdown-gfm-footnote-definition", 3, "degraded"),
            ("markdown-paragraph", 3, "preserved"),
            ("markdown-gfm-footnote-definition", 5, "degraded"),
            ("markdown-paragraph", 5, "preserved"),
        ])
    );
}

#[test]
fn constructs_inside_a_dropped_definition_are_degraded() {
    let (source, found) = assessed("[^n]\n\n[^N]: a\n\n[^n]: [l](/u)\n\n[^N]: > q\n");
    assert_eq!(source, "[^N]\n\n[^N]: a\n");
    assert_eq!(
        found,
        rows(&[
            ("markdown-paragraph", 1, "preserved"),
            ("markdown-gfm-footnote-call", 1, "preserved"),
            ("markdown-gfm-footnote-definition", 3, "degraded"),
            ("markdown-paragraph", 3, "preserved"),
            ("markdown-gfm-footnote-definition", 5, "degraded"),
            ("markdown-paragraph", 5, "degraded"),
            ("markdown-link", 5, "degraded"),
            ("markdown-gfm-footnote-definition", 7, "degraded"),
            ("markdown-block-quote", 7, "degraded"),
            ("markdown-paragraph", 7, "preserved"),
        ])
    );
}

#[test]
fn a_repeated_definition_in_a_list_item_is_assessed() {
    let (_, found) =
        assessed("[^n][^m]\n\n- [^m]: <http://x.y>\n  \n  [^N]: `c`\n  \n  [^N]: [l](/u)\n");
    assert_eq!(
        found,
        rows(&[
            ("markdown-paragraph", 1, "preserved"),
            ("markdown-gfm-footnote-call", 1, "preserved"),
            ("markdown-gfm-footnote-call", 1, "preserved"),
            ("markdown-list-unordered", 3, "preserved"),
            ("markdown-gfm-footnote-definition", 3, "degraded"),
            ("markdown-paragraph", 3, "degraded"),
            ("markdown-autolink", 3, "degraded"),
            ("markdown-gfm-footnote-definition", 5, "degraded"),
            ("markdown-paragraph", 5, "preserved"),
            ("markdown-code-text", 5, "preserved"),
            ("markdown-gfm-footnote-definition", 7, "degraded"),
            ("markdown-paragraph", 7, "degraded"),
            ("markdown-link", 7, "degraded"),
        ])
    );
}

#[test]
fn the_note_read_keeps_repaired_constructs() {
    let (_, found) = assessed("[^n]\n\n[^n]: a\n\n[^n]: b\n\nwww.foo\n");
    assert_eq!(
        found,
        rows(&[
            ("markdown-paragraph", 1, "preserved"),
            ("markdown-gfm-footnote-call", 1, "preserved"),
            ("markdown-gfm-footnote-definition", 3, "degraded"),
            ("markdown-paragraph", 3, "preserved"),
            ("markdown-gfm-footnote-definition", 5, "degraded"),
            ("markdown-paragraph", 5, "preserved"),
            ("markdown-paragraph", 7, "preserved"),
            ("markdown-literal-autolink", 7, "normalized"),
        ])
    );
    let (_, found) = assessed("[^n]: a\n\nwww.foo\n");
    assert_eq!(
        found,
        rows(&[
            ("markdown-gfm-footnote-definition", 1, "preserved"),
            ("markdown-paragraph", 1, "preserved"),
            ("markdown-paragraph", 3, "preserved"),
            ("markdown-literal-autolink", 3, "normalized"),
        ])
    );
}

#[test]
fn the_note_read_flattens_nested_links_as_the_import_does() {
    for input in [
        "[^n]\n\n[a [b](/z) [c] d](/l)\n\n[^n]: a\n\n[^n]: b\n",
        "[a [b](/z) [c] d](/l)\n\n[^q]: a\n",
    ] {
        let (_, found) = assessed(input);
        let links: Vec<_> = found
            .iter()
            .filter(|(code, _, _)| code == "markdown-link")
            .map(|(_, _, fidelity)| fidelity.as_str())
            .collect();
        assert_eq!(links, ["preserved"], "{input:?}");
    }
}

#[test]
fn the_rest_of_the_document_is_assessed_from_the_import_read() {
    // A task box over a matching definition, beside a repeated note.
    let (_, found) = assessed("[^n]\n\n[^n]: a\n\n[^n]: b\n\n- [x] task\n\n[x]: /u\n");
    assert_eq!(
        found,
        rows(&[
            ("markdown-paragraph", 1, "preserved"),
            ("markdown-gfm-footnote-call", 1, "preserved"),
            ("markdown-gfm-footnote-definition", 3, "degraded"),
            ("markdown-paragraph", 3, "preserved"),
            ("markdown-gfm-footnote-definition", 5, "degraded"),
            ("markdown-paragraph", 5, "preserved"),
            ("markdown-list-unordered", 7, "preserved"),
            ("markdown-paragraph", 7, "preserved"),
            ("markdown-definition", 9, "normalized"),
        ])
    );
    // The same task box in an uncalled note and in a dropped one.
    let (_, found) = assessed("[^q]: - [x] task\n\n[x]: /u\n");
    assert!(
        found.iter().all(|(code, _, _)| code != "markdown-link"),
        "{found:?}"
    );
    let (_, found) = assessed("[^n]\n\n[^n]: a\n\n[^n]: - [x] task\n\n[x]: /u\n");
    assert!(
        found.iter().all(|(code, _, _)| code != "markdown-link"),
        "{found:?}"
    );
}

#[test]
fn a_kept_note_inside_a_dropped_one_is_assessed_once() {
    let (_, found) = assessed("[^n]\n\n[^n]: a\n\n[^n]: [^m]: x\n\n[^m]\n");
    assert_eq!(
        found,
        rows(&[
            ("markdown-paragraph", 1, "preserved"),
            ("markdown-gfm-footnote-call", 1, "preserved"),
            ("markdown-gfm-footnote-definition", 3, "degraded"),
            ("markdown-paragraph", 3, "preserved"),
            ("markdown-gfm-footnote-definition", 5, "degraded"),
            ("markdown-gfm-footnote-definition", 5, "degraded"),
            ("markdown-paragraph", 5, "preserved"),
            ("markdown-paragraph", 7, "preserved"),
            ("markdown-gfm-footnote-call", 7, "preserved"),
        ])
    );
}

#[test]
fn a_dropped_note_inside_a_kept_one_inside_a_dropped_one_is_assessed() {
    let (_, found) = assessed("[^n][^m][^k]\n\n- [^n]: [^k]: *e*\n\n[^n]: [^m]: [^k]: y\n");
    let notes = found
        .iter()
        .filter(|(code, line, _)| code == "markdown-gfm-footnote-definition" && *line == 5)
        .count();
    assert_eq!(notes, 3, "{found:?}");
}
