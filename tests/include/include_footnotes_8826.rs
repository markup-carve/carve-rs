//! Includes in footnotes: the notes of an included file, the place of the backlink, and duplicate
//! definitions behind a selection (C2-N-053, C2-N-060, C2-N-075, C2-H-091).
use carve::api::{self, Entry, RenderOptions, RenderResult};
use carve::include::{Cause, Includes, Request};
use carve::lint::LintOptions;
use carve::options::Profile;
use std::sync::Arc;

type Files = &'static [(&'static str, &'static str)];

const BACK: &str =
    "<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a>";

fn includes(files: Files) -> Includes {
    Includes::new(Arc::new(move |request: &Request<'_>| {
        files
            .iter()
            .find(|(name, _)| *name == request.path)
            .map(|(name, text)| api::IncludeAnswer::new(*text, *name))
            .ok_or(Cause::NotFound)
    }))
}

fn rendered(source: &str, files: Files) -> RenderResult {
    let mut options = RenderOptions::default();
    options.includes = Some(includes(files));
    api::render_with_diagnostics(source, &options).expect("render")
}

/// The lines of the first note, without their indent.
fn note(source: &str, files: Files) -> String {
    let html = rendered(source, files).html;
    let (_, rest) = html.split_once("<li id=\"fn1\">\n").expect("a note");
    let (body, _) = rest.split_once("\n    </li>").expect("the end of the note");
    body.lines().map(str::trim).collect::<Vec<_>>().join("\n")
}

/// The offsets of the repeated definitions that lint reports in the included file.
fn linted(source: &str, files: Files) -> Vec<u64> {
    let mut options = LintOptions::default();
    options.includes = Some(includes(files));
    let found = api::lint(source, &options).expect("lint").diagnostics;
    let mut offsets: Vec<_> = found
        .iter()
        .filter(|d| d.code.to_string().starts_with("duplicate-"))
        .map(|d| d.range.expect("range").start_offset as u64)
        .collect();
    offsets.sort_unstable();
    offsets
}

fn duplicates(source: &str, files: Files) -> Vec<Entry> {
    let found = rendered(source, files).diagnostics;
    found
        .into_iter()
        .filter(|d| d.code.to_string().starts_with("duplicate-"))
        .collect()
}

#[test]
fn c2_n_053_a_file_that_a_note_includes_keeps_its_notes() {
    for files in [
        &[("a", "Z[^z]\n\n[^z]: inner\n")] as Files,
        &[("a", "{{ b }}\n"), ("b", "Z[^z]\n\n[^z]: inner\n")],
        &[("a", "- {{ b }}\n"), ("b", "Z[^z]\n\n[^z]: inner\n")],
    ] {
        let html = rendered("L[^n]\n\n[^n]: {{ a }}\n", files).html;
        assert!(html.contains("Z<a id=\"fnref2\" href=\"#fn2\""), "{html}");
        assert!(html.contains("<p>inner<a href=\"#fnref2\""), "{html}");
    }
}

#[test]
fn c2_h_091_the_backlink_joins_the_last_paragraph_of_an_include() {
    for (files, want) in [
        (&[("a", "Note text.\n")] as Files, "<p>Note text.{}</p>"),
        (&[("a", "One.\n\nTwo.\n")], "<p>One.</p>\n<p>Two.{}</p>"),
        (&[("a", "{{ b }}\n"), ("b", "B.\n")], "<p>B.{}</p>"),
        (&[("a", "P.\n\n%% c\n\n[x]: /u\n")], "<p>P.{}</p>"),
        (&[("a", "- x\n")], "<ul>\n<li>x</li>\n</ul>\n<p>{}</p>"),
        (&[("a", "")], "<p>{}</p>"),
        (&[], "<p>{{ a }}{}</p>"),
        (&[("a", "{{ b }}\n")], "<p>{{ b }}{}</p>"),
    ] {
        let want = want.replace("{}", BACK);
        assert_eq!(note("L[^n]\n\n[^n]: {{ a }}\n", files), want);
    }
}

#[test]
fn c2_h_091_the_backlink_closes_the_caption_of_an_unexpanded_include() {
    assert_eq!(
        note("L[^n]\n\n[^n]: {{ a @code }}\n    ^ Cap\n", &[]),
        format!("<p>{{{{ a @code }}}}</p>\n<p>Cap{BACK}</p>")
    );
}

#[test]
fn c2_h_091_the_backlink_joins_a_block_that_the_profile_degrades() {
    let mut options = RenderOptions::default();
    options.profile = Profile::Article;
    for (raw, want) in [
        ("```=html\n    <b>1</b>\n", "<p>&lt;b&gt;1&lt;/b&gt;{}</p>"),
        ("```=latex\n    foo\n", "<p>foo{}</p>"),
        ("```=html\n", "<p>x{}</p>"),
    ] {
        let source = format!("L[^n]\n\n[^n]: x\n\n    {raw}    ```\n");
        let html = api::render_with_diagnostics(&*source, &options)
            .expect("render")
            .html;
        assert!(html.contains(&want.replace("{}", BACK)), "{html}");
    }
}

#[test]
fn c2_n_055_a_caption_of_an_unexpanded_include_reads_the_notes_of_its_file() {
    let files: Files = &[("a", "{{ gone @code }}\n^ Cap u[^z]\n\n[^z]: own\n")];
    let html = rendered("T[^z]\n\n{{ a }}\n\n[^z]: top\n", files).html;
    assert!(html.contains("<p>top<a href=\"#fnref1\""), "{html}");
    assert!(html.contains("<p>own<a href=\"#fnref2\""), "{html}");
}

#[test]
fn c2_n_090_a_snippet_repeated_behind_a_selection_is_reported_once() {
    let files: Files = &[("a", "x\n\n{$s}: one\n\n{$s}: two\n")];
    for source in ["{{ a @lines:1-1 }}", "{{ a }}"] {
        let found = duplicates(&format!("{{$s}}: top\n\n{source}\n"), files);
        let starts: Vec<_> = found
            .iter()
            .map(|d| d.range.expect("range").start_offset)
            .collect();
        assert_eq!(starts, [15, 4], "{source}");
    }
}

#[test]
fn a_finding_in_the_selected_lines_names_the_selected_copy() {
    const FILE: &str = "A[^d]\n\n[^d]: one\n\n    :::\n    open\n\n    more\n";
    let found = rendered("{{ f @lines:5-5 }}\n", &[("f", FILE)]).diagnostics;
    let entry = found
        .iter()
        .find(|d| d.code == "unclosed-container-fence")
        .expect("a finding");
    assert_eq!(entry.path.as_deref(), Some("/children/0/children/0"));
}

#[test]
fn c2_n_060_a_duplicate_outside_the_selection_is_reported() {
    const F: &str = "x\n\nT[^d]\n\n[^d]: one\n\n[^d]: two\n";
    const S: &str = "# A\n\na\n\n# B\n\n[^d]: one\n\n[^d]: two\n";
    for (source, files, start) in [
        ("{{ f }}\n", &[("f", F)] as Files, 21),
        ("{{ f @lines:1-1 }}\n", &[("f", F)], 21),
        ("{{ f @lines:7-7 }}\n", &[("f", F)], 10),
        ("{{ f #A }}\n", &[("f", S)], 24),
        ("{{ g }}\n", &[("g", "{{ f @lines:1-1 }}\n"), ("f", F)], 21),
    ] {
        let found = duplicates(source, files);
        assert_eq!(found.len(), 1, "{source} {found:?}");
        let entry = &found[0];
        assert_eq!(entry.code, "duplicate-footnote-definition");
        assert_eq!(entry.file.as_deref(), Some("f"));
        assert_eq!(entry.included_by.len(), files.len(), "{source}");
        assert_eq!(entry.range.expect("range").start_offset, start, "{source}");
    }
}

#[test]
fn c2_n_086_lint_reports_the_repeated_definitions_of_the_selected_lines() {
    let files: Files = &[
        ("a", "x\n\n[^f]: 1\n\n[^f]: 2\n\n{$s}: 1\n\n{$s}: 2\n"),
        ("b", "x\n\n[a]: /x\n[a]: /y\n"),
        (
            "c",
            "# S\n\n[^f]: 2\n\ny\n\n# T\n\n[^f]: 1\n\n[^f]: 3\n\nq\n",
        ),
    ];
    for (source, want) in [
        ("{{ a }}\n", vec![12, 31]),
        ("{{ a @lines:1-1 }}\n", vec![]),
        ("{{ a @lines:5-5 }}\n", vec![]),
        ("{{ a @lines:1-6 }}\n", vec![12]),
        ("L[^n]\n\n[^n]: {{ a }}\n", vec![12, 31]),
        ("{{ b @lines:1-1 }}\n\n{{ b @lines:3-4 }}\n", vec![11]),
        ("{{ c #S }}\n", vec![]),
        ("{{ c #T }}\n", vec![22, 31]),
    ] {
        assert_eq!(linted(source, files), want, "{source}");
    }
}

#[test]
fn a_prepared_lint_keeps_the_parse_findings_behind_a_selection() {
    let files: Files = &[("a", "x\n\n[^f]: 1\n\n[^f]: 2\n")];
    let source = "{{ a @lines:1-1 }}\n";
    let mut options = LintOptions::default();
    options.includes = Some(includes(files));
    let prepared = api::prepare_lint(source, &options).expect("prepare lint");
    let codes: Vec<_> = prepared
        .diagnostics()
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes, ["duplicate-footnote-definition"]);
    assert_eq!(linted(source, files), Vec::<u64>::new());
}
