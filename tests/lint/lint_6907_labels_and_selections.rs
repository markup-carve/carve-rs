//! Lint of comments in labels (C2-I-072, C2-I-077, C2-I-087) and of selected includes (C2-N-020, C2-N-086).
use carve::include::{Cause, Includes, Request};
use carve::lint::{LintOptions, lint};
use std::sync::Arc;

fn options(files: &'static [(&'static str, &'static str)]) -> LintOptions {
    let resolver = Arc::new(move |request: &Request<'_>| {
        (files
            .iter()
            .find(|(name, _)| *name == request.path)
            .map(|(name, text)| (text.as_bytes().to_vec(), (*name).into()))
            .ok_or(Cause::NotFound))
        .map(|(text, id): (Vec<u8>, String)| carve::api::IncludeAnswer::new(text, id))
    });
    {
        let mut value = LintOptions::default();
        value.includes = Some(Includes::new(resolver));
        value
    }
}

fn findings(source: &str, files: &'static [(&'static str, &'static str)]) -> Vec<String> {
    lint(source, &options(files))
        .iter()
        .map(|d| {
            let pos = d.pos.expect("position");
            let sites: Vec<String> = d
                .included_by
                .iter()
                .map(|s| format!(" <{}:{}", s.line, s.column))
                .collect();
            format!(
                "{}:{}:{} {}{}",
                d.file.as_deref().unwrap_or("main.crv"),
                pos.start_line,
                pos.start_column,
                d.code,
                sites.concat()
            )
        })
        .collect()
}

#[test]
fn a_spaced_bracket_pair_is_no_reference_label() {
    assert_eq!(findings("[x] [a %% b]\n", &[]), Vec::<String>::new());
}

#[test]
fn a_glued_reference_label_still_reports() {
    assert_eq!(
        findings("[x][a %% b]\n", &[]),
        ["main.crv:1:6 comment-in-reference-label"]
    );
}

#[test]
fn a_footnote_label_reports() {
    assert_eq!(
        findings("[^a %% b]\n", &[]),
        ["main.crv:1:4 comment-in-reference-label"]
    );
    assert_eq!(
        findings("Text [^a %% b].\n", &[]),
        ["main.crv:1:9 comment-in-reference-label"]
    );
}

#[test]
fn comment_needs_a_real_reference_label_opener() {
    for source in [
        "\\[^a %% b]\n",
        "x ^[^a %% b] y\n",
        "[x\\][a %% b]\n",
        "[x]\\[a %% b]\n",
        "x ^[a [^b %% c] y]\n",
        "[x][a %% b\\]\n",
    ] {
        assert_eq!(findings(source, &[]), Vec::<String>::new(), "{source:?}");
    }
    for source in [
        "[x][a %% b]\n",
        "[^a %% b]\n",
        "[x][a[b %% c]\n",
        "[^a[b %% c]\n",
        "x ^[a [x][b %% c] y]\n",
    ] {
        assert!(
            findings(source, &[])
                .iter()
                .any(|finding| finding.contains("comment-in-reference-label")),
            "{source:?}"
        );
    }
}

#[test]
fn a_caret_in_image_content_opens_no_footnote_label() {
    // C2-I-074: `![` takes its content literally, so the pair can carry a label.
    for source in [
        "![^][ %%]",
        "![^a][ %%]",
        "![^a][k %% b]",
        "!![^a][ %%]",
        "![^[a]][k %%]",
        // `[^]` has no label, so its closer ends the outer pair (C2-I-087).
        "[[^][ %%]",
        "[[^ ][k %% b]",
    ] {
        assert!(
            findings(source, &[])
                .iter()
                .any(|finding| finding.contains("comment-in-reference-label")),
            "{source:?}"
        );
    }
    // No label forms without the comment: image content, or a footnote reference (C2-I-087).
    for source in [
        "![^a %% b]",
        "[^a][ %%]",
        "[^][ %%]",
        "\\![^a][ %%]",
        "![a [^b][ %%]",
        "![^a][k][ %%]",
    ] {
        assert!(
            findings(source, &[])
                .iter()
                .all(|finding| !finding.contains("comment-in-reference-label")),
            "{source:?}"
        );
    }
}

#[test]
fn escaped_and_inline_note_labels_stay_clear_across_1200_surroundings() {
    let cases = ["\\[^a %% b]", "x ^[^a %% b] y", "[x\\][a %% b]"];
    let containers = ["", "> ", "- ", "1. "];
    let shifts = ["", " ", "  ", "   "];
    let prefixes = ["", "x ", "[q] ", "\\[ ", "`c` "];
    let suffixes = ["", " z", " [q]", " *z*", " `x`"];
    let mut checked = 0;
    for case in cases {
        for container in containers {
            for shift in shifts {
                for prefix in prefixes {
                    for suffix in suffixes {
                        let source = format!("{container}{shift}{prefix}{case}{suffix}\n");
                        assert!(
                            findings(&source, &[])
                                .iter()
                                .all(|finding| !finding.contains("comment-in-reference-label")),
                            "{source:?}"
                        );
                        checked += 1;
                    }
                }
            }
        }
    }
    assert_eq!(checked, 1200);
}

#[test]
fn link_text_and_a_shortcut_take_no_label() {
    assert_eq!(
        findings("[a %% b][r]\n\n[r]: /u\n", &[]),
        ["main.crv:3:1 unused-link-reference-definition"]
    );
    assert_eq!(findings("[a %% b]\n", &[]), Vec::<String>::new());
    assert_eq!(findings("[a %% b](/u) c\n", &[]), Vec::<String>::new());
}

#[test]
fn a_comment_that_takes_no_closer_leaves_no_label_unclosed() {
    assert_eq!(findings("[x][a %% b\n", &[]), Vec::<String>::new());
}

#[test]
fn a_region_is_linted_without_the_definitions_appended_to_it() {
    assert_eq!(
        findings(
            "{{ b.crv @region:k }}\n",
            &[(
                "b.crv",
                "%% #region k\nSee nothing.\n%% #endregion k\n\n[s]: /u\n"
            )],
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_definition_inside_the_region_still_reports() {
    assert_eq!(
        findings(
            "{{ b.crv @region:k }}\n",
            &[(
                "b.crv",
                "See [t][].\n\n%% #region k\n[s]: /u\n%% #endregion k\n\n[t]: /t\n"
            )],
        ),
        ["b.crv:4:1 unused-link-reference-definition <1:1"]
    );
}

#[test]
fn a_duplicate_id_of_a_second_site_names_that_site() {
    assert_eq!(
        findings(
            "{{ a.crv }}\n\n{{ a.crv @lines:1-2 }}\n",
            &[("a.crv", "{#x}\n# H\n")],
        ),
        ["a.crv:1:2 duplicate-id <3:1"]
    );
}

#[test]
fn a_table_region_reads_its_markers_as_the_expansion_does() {
    assert_eq!(
        findings(
            "{table}\n{{ t.csv @region:k @code:csv }}\n",
            &[(
                "t.csv",
                "a,b\n%% #region k\n1,\"x\n%% #endregion k\ny\"\n2,z\n%% #endregion k\n\u{202e}\n"
            )],
        ),
        Vec::<String>::new()
    );
}
