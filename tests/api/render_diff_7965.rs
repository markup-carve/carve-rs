//! Every staged renderDiff case of the shared corpus (spec-conformance/diff-render.json).

use crate::holds::{Gate, Holds};
use carve::api::{self, RenderOptions};
use carve::include::{Cause, Includes, Request};
use carve::options::Profile;
use serde_json::Value;

/// `(case id, the clause it does not pass yet)`.
const HELD: Holds = &[
    (
        "DR-044",
        "carve-rs#6533: the id of a glossary term without positions",
    ),
    ("DR-076", "carve#9023: the blocks of an expanded include"),
    ("DR-077", "carve#9023: the blocks of an expanded include"),
    ("DR-078", "carve#9023: the blocks of an expanded include"),
    ("DR-079", "carve#9023: the blocks of an expanded include"),
    ("DR-080", "carve#9023: the blocks of an expanded include"),
    ("DR-081", "carve#9023: the blocks of an expanded include"),
    ("DR-082", "carve#9023: the blocks of an expanded include"),
    ("DR-083", "carve#9023: the blocks of an expanded include"),
    ("DR-084", "carve#9023: the blocks of an expanded include"),
    ("DR-085", "carve#9023: the blocks of an expanded include"),
    ("DR-089", "carve#9023: the blocks of an expanded include"),
    ("DR-090", "carve#8736: a generated diff case"),
    ("DR-091", "carve#8736: a generated diff case"),
    ("DR-092", "carve#8736: a generated diff case"),
    ("DR-093", "carve#8736: a generated diff case"),
    ("DR-094", "carve#8736: a generated diff case"),
];

/// A resolver that serves exactly `files`, each under its name.
fn serving(files: &Value) -> Includes {
    let files = files.clone();
    Includes::new(std::sync::Arc::new(move |request: &Request<'_>| {
        let text = files[request.path]["text"]
            .as_str()
            .ok_or(Cause::NotFound)?;
        Ok(api::IncludeAnswer::new(
            text.as_bytes().to_vec(),
            request.path,
        ))
    }))
}

fn options(case: &Value) -> RenderOptions {
    let mut opts = RenderOptions::default();
    if let Some(name) = case.pointer("/options/profile").and_then(Value::as_str) {
        opts.profile = name.parse::<Profile>().ok().unwrap();
    }
    if let Some(raw) = case.pointer("/options/rawHtml").and_then(Value::as_bool) {
        opts.raw_html = raw;
    }
    if let Some(shift) = case.pointer("/options/headingShift") {
        opts.heading_shift = serde_json::from_value(shift.clone()).unwrap();
    }
    if let Some(form) = case.pointer("/options/softBreak").and_then(Value::as_str) {
        opts.soft_break = form.parse().ok().unwrap();
    }
    if let Some(on) = case
        .pointer("/options/sourceLines")
        .and_then(Value::as_bool)
    {
        opts.source_lines = on;
    }
    if let Some(on) = case.pointer("/options/roundtrip").and_then(Value::as_bool) {
        opts.roundtrip = on;
    }
    opts
}

fn host(case: &Value) -> api::Carve {
    let mut host = api::Carve::new();
    let names = case
        .pointer("/options/extensions")
        .and_then(Value::as_array);
    for name in names.into_iter().flatten().map(|n| n.as_str().unwrap()) {
        let renderer = case.pointer("/options/renderers").and_then(|r| r.get(name));
        let options = api::StandardOptions::new().with_renderer(renderer.is_some());
        host.enable_standard(name.parse().unwrap(), options)
            .unwrap();
    }
    host
}

#[test]
fn every_staged_diff_render_case_passes() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/spec-conformance/diff-render.json"
    );
    let corpus: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut gate = Gate::new("renderDiff cases", HELD);
    for case in corpus["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let known = [
            "options",
            "id",
            "summary",
            "clauses",
            "before",
            "after",
            "expected",
            "beforeFiles",
            "afterFiles",
            "expectedFail",
        ];
        assert!(
            case.as_object()
                .unwrap()
                .keys()
                .all(|k| known.contains(&k.as_str())),
            "{id}: unknown case field"
        );
        for key in case["options"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, _)| key)
        {
            assert!(
                matches!(
                    key.as_str(),
                    "profile"
                        | "rawHtml"
                        | "headingShift"
                        | "roundtrip"
                        | "extensions"
                        | "renderers"
                        | "softBreak"
                        | "sourceLines"
                ),
                "{id}: option {key}"
            );
        }
        let opts = options(case);
        let host = host(case);
        let source_lines = opts.source_lines;
        let parse = |side: &str| {
            let mut opts = opts.parse_options();
            opts.positions = source_lines;
            opts.includes = case.get(format!("{side}Files")).map(serving);
            host.parse(case[side].as_str().unwrap(), &opts).unwrap()
        };
        let actual = host
            .render_diff(&parse("before"), &parse("after"), &opts)
            .unwrap();
        gate.check(
            id,
            actual == case["expected"]["html"].as_str().unwrap(),
            || actual.clone(),
        );
    }
    gate.finish();
}

fn diff(before: &str, after: &str, opts: &RenderOptions) -> String {
    let old = api::parse(before, &opts.parse_options()).unwrap();
    let next = api::parse(after, &opts.parse_options()).unwrap();
    api::render_diff(&old, &next, opts).unwrap()
}

#[test]
fn degraded_blocks_resolve_against_the_authored_definitions() {
    let mut opts = RenderOptions::default();
    opts.profile = Profile::Comment;
    assert_eq!(
        diff("[a]: /url\n\nSee [a].\n", "[a]: /url\n\nSee [a]!\n", &opts),
        "<p>See <a href=\"/url\" rel=\"nofollow ugc\">a</a><del class=\"carve-diff\">.</del><ins class=\"carve-diff\">!</ins></p>",
    );
}

#[test]
fn a_changed_definition_attribute_marks_the_anchored_use() {
    assert_eq!(
        diff(
            "{.c}\n[a]: /url\n\nA [text][a] b\n",
            "[a]: /url\n\nA [text][a] b\n",
            &RenderOptions::default()
        ),
        "<p>A <del class=\"carve-diff\"><a href=\"/url\" class=\"c\">text</a></del><ins class=\"carve-diff\"><a href=\"/url\">text</a></ins> b</p>",
    );
}

#[test]
fn a_fragment_keeps_the_abbreviation_definitions() {
    assert_eq!(
        diff(
            "Old.\n\n*[HTML]: Hyper\n",
            "HTML here.\n\n*[HTML]: Hyper\n",
            &RenderOptions::default()
        ),
        "<p><ins class=\"carve-diff\"><abbr title=\"Hyper\">HTML</abbr></ins><del class=\"carve-diff\">Old</del><ins class=\"carve-diff\"> here</ins>.</p>",
    );
}

#[test]
fn renumbered_notes_are_marked_with_their_old_numbers() {
    let html = diff(
        "A b[^a].\n\nC[^b] d.\n\n[^a]: x\n[^b]: y\n",
        "New[^z].\n\nA b[^a].\n\nC[^b] e.\n\n[^z]: z\n[^a]: x\n[^b]: y\n",
        &RenderOptions::default(),
    );
    let body = html
        .split("\n<del class=\"carve-diff\">\n  <section")
        .next()
        .unwrap();
    assert_eq!(
        body,
        "<ins class=\"carve-diff\">\n  <p>New<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>.</p>\n</ins>\n\
         <p>A b<del class=\"carve-diff\"><a href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></del><ins class=\"carve-diff\"><a id=\"fnref2\" href=\"#fn2\" role=\"doc-noteref\"><sup>2</sup></a></ins>.</p>\n\
         <p>C<del class=\"carve-diff\"><a href=\"#fn2\" role=\"doc-noteref\"><sup>2</sup></a></del><ins class=\"carve-diff\"><a id=\"fnref3\" href=\"#fn3\" role=\"doc-noteref\"><sup>3</sup></a></ins> <del class=\"carve-diff\">d</del><ins class=\"carve-diff\">e</ins>.</p>",
    );
}

#[test]
fn a_renumbered_note_with_attributes_is_marked() {
    let html = diff(
        "A[^a]{.c}.\n\n[^a]: x\n",
        "New[^z].\n\nA[^a]{.c}.\n\n[^z]: z\n[^a]: x\n",
        &RenderOptions::default(),
    );
    assert!(
        html.contains("<p>A<del class=\"carve-diff\"><a href=\"#fn1\" role=\"doc-noteref\" class=\"c\"><sup>1</sup></a></del><ins class=\"carve-diff\">"),
        "{html}"
    );
}

#[test]
fn deleted_captioned_quote_keeps_note_reference_order() {
    let html = diff(
        "> A[^a].\n^ C[^b].\n\n[^a]: aa\n[^b]: bb\n",
        "",
        &RenderOptions::default(),
    );
    let body = html.split("<section role=\"doc-endnotes\"").next().unwrap();
    assert!(
        body.contains("A<a href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>"),
        "{html}"
    );
    assert!(
        body.contains("C<a href=\"#fn2\" role=\"doc-noteref\"><sup>2</sup></a>"),
        "{html}"
    );
}

#[test]
fn a_later_duplicate_does_not_hide_the_changed_first_definition() {
    assert_eq!(
        diff(
            "{.c}\n[a]: /url\n[a]: /other\n\nA [text][a] b\n",
            "[a]: /url\n[a]: /other\n\nA [text][a] b\n",
            &RenderOptions::default(),
        ),
        "<p>A <del class=\"carve-diff\"><a href=\"/url\" class=\"c\">text</a></del><ins class=\"carve-diff\"><a href=\"/url\">text</a></ins> b</p>",
    );
}

/// C2-H-208, C2-H-021: a changed heading below level six keeps its `div` in every place a heading has (carve-rs#6197).
#[test]
fn a_changed_heading_below_level_six_keeps_its_element() {
    let raw = "`<div>r</div>`{=html}";
    for (before, after, sections, expected) in [
        (
            "====== Old\n",
            "====== New\n",
            false,
            r#"<div role="heading" aria-level="7" id="New"><del class="carve-diff">Old</del><ins class="carve-diff">New</ins></div>"#.to_owned(),
        ),
        (
            "> ====== Old\n",
            "> ====== New\n",
            true,
            "<blockquote>\n  <div role=\"heading\" aria-level=\"7\" id=\"New\"><del class=\"carve-diff\">Old</del><ins class=\"carve-diff\">New</ins></div>\n</blockquote>".to_owned(),
        ),
        (
            &format!("====== Old {raw}\n"),
            &format!("====== New {raw}\n"),
            false,
            r#"<div role="heading" aria-level="7" id="New"><del class="carve-diff">Old</del><ins class="carve-diff">New</ins> <div>r</div></div>"#.to_owned(),
        ),
        (
            "===== Old\n",
            "===== New\n",
            false,
            r#"<h6 id="New"><del class="carve-diff">Old</del><ins class="carve-diff">New</ins></h6>"#.to_owned(),
        ),
    ] {
        let mut opts = RenderOptions::default();
        opts.heading_shift = 1;
        opts.raw_html = true;
        opts.sections = sections;
        assert_eq!(diff(before, after, &opts), expected);
    }
}

/// C2-H-005: a line break inside such a heading has no indent.
#[test]
fn a_heading_below_level_six_keeps_its_soft_break_lines_in_place() {
    let mut opts = RenderOptions::default();
    opts.heading_shift = 1;
    for lead in ["", "\u{2003}"] {
        let lines = |word: &str| format!("====== {word}\n       {lead}*b*\n");
        let html = diff(&lines("Old"), &lines("New"), &opts);
        assert!(
            html.contains(&format!("</ins>\n{lead}<strong>b</strong></div>")),
            "{html}"
        );
        let html = diff("p\n", &lines("New"), &opts);
        assert!(
            html.contains(&format!(
                "    <div role=\"heading\" aria-level=\"7\">New\n{lead}<strong>b</strong></div>"
            )),
            "{html}"
        );
    }
}

/// carve#8656 point 2, C2-H-005: a first line that writes nothing does not
/// indent the line break behind it.
#[test]
fn a_heading_below_level_six_with_an_empty_first_line_keeps_its_break_in_place() {
    let mut opts = RenderOptions::default();
    opts.heading_shift = 1;
    let html = diff("p\n", "====== `x`{=tex}\n       *New*\n", &opts);
    assert_eq!(
        html,
        "<del class=\"carve-diff\">\n  <p>p</p>\n</del>\n<section id=\"New\">\n  <ins class=\"carve-diff\">\n    <div role=\"heading\" aria-level=\"7\">\n<strong>New</strong></div>\n  </ins>\n</section>"
    );
}

/// carve#8656 point 2: several empty lines, raw divs in the heading, and an
/// authored heading container whose content starts with raw HTML.
#[test]
fn a_heading_with_empty_lines_and_raw_divs_keeps_its_text_lines_in_place() {
    let mut opts = RenderOptions::default();
    opts.heading_shift = 1;
    opts.raw_html = true;
    let inserted = |source: &str| diff("p\n", source, &opts);
    for (source, part) in [
        (
            "====== `x`{=tex}\n       `y`{=tex}\n       *a*\n",
            "aria-level=\"7\">\n\n<strong>a</strong></div>\n  </ins>",
        ),
        (
            "====== `x`{=tex}\n       `<div>`{=html}\n",
            "aria-level=\"7\">\n<div></div>\n  </ins>",
        ),
        (
            "====== a `</div>`{=html} c\n       *b*\n",
            "\n<strong>b</strong></div>\n  </ins>",
        ),
        (
            "====== a `<div>y</div>`{=html}\n       *b*\n",
            "</div>\n<strong>b</strong></div>\n  </ins>",
        ),
        (
            "{role=heading aria-level=7}\n:::\n``` =html\nabc\n```\n\n*b*\n:::\n",
            "\nabc\n    <p><strong>b</strong></p>\n  </div>\n</ins>",
        ),
    ] {
        let html = inserted(source);
        assert!(html.contains(part), "{source:?}\n{html}");
    }
}

/// A text line that leads with an em space is not block layout, behind a
/// balanced raw div or behind an empty first line.
#[test]
fn an_em_space_text_line_stays_in_its_heading() {
    let mut opts = RenderOptions::default();
    opts.heading_shift = 1;
    opts.raw_html = true;
    for (source, part) in [
        (
            "====== a `<div>y</div>`{=html}\n       \u{2003}*b*\n",
            "</div>\n\u{2003}<strong>b</strong></div>\n  </ins>",
        ),
        (
            "====== `x`{=tex}\n       \u{2003}*b*\n",
            "aria-level=\"7\">\n\u{2003}<strong>b</strong></div>\n  </ins>",
        ),
    ] {
        let html = diff("p\n", source, &opts);
        assert!(html.contains(part), "{source:?}\n{html}");
    }
}

/// carve#8682 point 3: a first and a last line that write nothing leave a closing tag alone.
#[test]
fn a_heading_with_empty_first_and_last_lines_keeps_its_lines_in_place() {
    let mut opts = RenderOptions::default();
    opts.heading_shift = 1;
    let source = "====== `x`{=tex}\n       *b*\n       `y`{=tex}\n";
    let html = diff("p\n", source, &opts);
    assert!(
        html.contains(
            "\n    <div role=\"heading\" aria-level=\"7\">\n<strong>b</strong>\n</div>\n  </ins>"
        ),
        "{html}"
    );
    let html = diff(
        "p\n",
        &format!("> {}", source.replace("\n ", "\n>  ")),
        &opts,
    );
    assert!(
        html.contains("aria-level=\"7\" id=\"b\">\n<strong>b</strong>\n</div>\n"),
        "{html}"
    );
    opts.raw_html = true;
    let container = "{role=heading aria-level=7}\n:::\n``` =html\n<b>r</b>\n```\n\n*b*\n:::\n";
    let html = diff("p\n", container, &opts);
    assert!(
        html.contains("\n    <p><strong>b</strong></p>\n  </div>\n</ins>"),
        "{html}"
    );
    let raw = "{role=heading aria-level=7}\n:::\n``` =html\n<b>r</b>\n```\n:::\n";
    let html = diff("p\n", raw, &opts);
    assert!(
        html.contains("\n  <div role=\"heading\" aria-level=\"7\">\n")
            && html.contains("\n  </div>\n</ins>"),
        "{html}"
    );
}
