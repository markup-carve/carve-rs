//! `render_diff` of the footnote section under options that a deleted region restricts (carve-rs#6280).

use carve::api::{self, RenderOptions};

fn diff(before: &str, after: &str, opts: &RenderOptions) -> String {
    let old = api::parse(before, &opts.parse_options()).unwrap();
    let next = api::parse(after, &opts.parse_options()).unwrap();
    api::render_diff(&old, &next, opts).unwrap()
}

fn roundtrip() -> RenderOptions {
    let mut opts = RenderOptions::default();
    opts.roundtrip = true;
    opts
}

/// C2-H-220
#[test]
fn an_unchanged_footnote_section_is_not_marked_under_roundtrip() {
    let html = diff(
        "a x[^1]\n\n[^1]: n\n\n[^2]: m\n",
        "n a x[^1]\n\n[^1]: n\n\n[^2]: m\n",
        &roundtrip(),
    );
    assert_eq!(
        html,
        r##"<p><ins class="carve-diff">n </ins>a x<a id="fnref1" href="#fn1" role="doc-noteref" data-carve-footnote-label="1"><sup>1</sup></a></p>
<section role="doc-endnotes" aria-label="Footnotes">
  <hr>
  <ol>
    <li id="fn1" data-carve-footnote-label="1">
      <p>n<a href="#fnref1" role="doc-backlink" aria-label="Back to reference">↩</a></p>
    </li>
  </ol>
</section>"##
    );
}

/// C2-H-220: the note stays, whatever else its live render writes.
#[test]
fn an_unchanged_note_is_not_marked_under_options_a_deleted_region_restricts() {
    let mut lines = RenderOptions::default();
    lines.source_lines = true;
    let mut raw = RenderOptions::default();
    raw.raw_html = true;
    for (before, after, opts) in [
        ("a^[n]\n", "a b^[n]\n", roundtrip()),
        (
            "{$v}: k\n\na[^1]\n\n[^1]: {{ $v }}\n",
            "{$v}: k\n\n{{ $v }} a[^1]\n\n[^1]: {{ $v }}\n",
            roundtrip(),
        ),
        ("a[^1]\n\n[^1]: n\n", "b\n\na[^1]\n\n[^1]: n\n", lines),
        (
            "a[^1]\n\n[^1]: `<b>n</b>`{=html}\n",
            "a b[^1]\n\n[^1]: `<b>n</b>`{=html}\n",
            raw,
        ),
    ] {
        let html = diff(before, after, &opts);
        assert_eq!(
            html.matches("<section role=\"doc-endnotes\"").count(),
            1,
            "{html}"
        );
        assert!(html.contains("\n<section role=\"doc-endnotes\""), "{html}");
    }
}

/// C2-H-222: a changed, added or removed note marks the section, and the old one carries nothing.
#[test]
fn a_changed_section_is_marked_and_its_old_side_has_no_carrier() {
    let one = "a[^1]\n\n[^1]: n\n";
    let two = "a[^1][^2]\n\n[^1]: n\n\n[^2]: m\n";
    for (before, after) in [(one, "a[^1]\n\n[^1]: m\n"), (one, two), (two, one)] {
        let html = diff(before, after, &roundtrip());
        let (old, next) = html
            .split_once("</del>\n<ins class=\"carve-diff\">\n  <section")
            .unwrap();
        let old = old
            .split_once("<del class=\"carve-diff\">\n  <section")
            .unwrap()
            .1;
        assert!(!old.contains("data-carve-"), "{html}");
        assert!(!old.contains("id=\"fn"), "{html}");
        assert!(
            next.contains("<li id=\"fn1\" data-carve-footnote-label=\"1\">"),
            "{html}"
        );
    }
}

/// C2-H-222: a section tag in the raw HTML of a note does not hide the note.
#[test]
fn a_note_with_a_section_tag_in_raw_html_keeps_its_section() {
    let mut opts = RenderOptions::default();
    opts.raw_html = true;
    for raw in ["<!-- <section> -->", "<!-- </section> -->"] {
        let note = |text: &str| format!("a[^1]\n\n[^1]: `{raw}`{{=html}} {text}\n");
        let removed = diff(&note("note"), "a\n", &opts);
        assert!(
            removed.contains("<del class=\"carve-diff\">\n  <section"),
            "{removed}"
        );
        assert!(removed.contains(" note<a href"), "{removed}");
        let changed = diff(&note("one"), &note("two"), &opts);
        assert!(changed.contains(" one<a href"), "{changed}");
        assert!(changed.contains(" two<a href"), "{changed}");
    }
}

/// The losses of the old side refuse under `strict_losses`, whether its notes changed or not.
#[test]
fn an_old_side_that_loses_a_note_refuses_under_strict_losses() {
    let mut opts = RenderOptions::default();
    opts.profile = api::Profile::Comment;
    opts.strict_losses = true;
    let old = api::parse("= Title^[note]\n", &opts.parse_options()).unwrap();
    let next = api::parse("a\n", &opts.parse_options()).unwrap();
    assert!(api::render_diff(&old, &next, &opts).is_err());
}
