//! `render_diff` reads the blocks of an expanded include in its place (C2-N-075, C2-H-219, C2-H-220).

use carve::api::{self, IncludeAnswer, RenderOptions, Tree};
use carve::include::{Cause, Includes, Request};
use carve::options::Profile;
use std::sync::Arc;

const DEL: &str = "<del class=\"carve-diff\">";
const INS: &str = "<ins class=\"carve-diff\">";
const CHANGED: &str = "<del class=\"carve-diff\">old</del><ins class=\"carve-diff\">new</ins> text";

type Files<'a> = &'a [(&'a str, &'a str)];

const OLD: Files<'static> = &[
    ("f", "old text\n"),
    ("outer", "{{ f }}\n"),
    ("same", "same\n"),
];
const NEW: Files<'static> = &[
    ("f", "new text\n"),
    ("outer", "{{ f }}\n"),
    ("same", "same\n"),
    ("twin", "same\n"),
];

fn read(source: &str, files: Files<'_>) -> Tree {
    let owned = |(name, text): &(&str, &str)| ((*name).to_string(), (*text).to_string());
    let files: std::collections::HashMap<_, _> = files.iter().map(owned).collect();
    let mut options = RenderOptions::default().parse_options();
    options.includes = Some(Includes::new(Arc::new(move |request: &Request<'_>| {
        let text = files.get(request.path).ok_or(Cause::NotFound)?;
        Ok(IncludeAnswer::new(text.as_bytes().to_vec(), request.path))
    })));
    api::parse(source, &options).unwrap()
}

fn between(old: &Tree, next: &Tree, options: &RenderOptions) -> String {
    api::render_diff(old, next, options).unwrap()
}

fn diff(source: &str, old: Files<'_>, next: Files<'_>, options: &RenderOptions) -> String {
    between(&read(source, old), &read(source, next), options)
}

fn plain(source: &str) -> String {
    diff(source, OLD, NEW, &RenderOptions::default())
}

fn roundtrip() -> RenderOptions {
    let mut options = RenderOptions::default();
    options.roundtrip = true;
    options
}

fn under(profile: Profile) -> RenderOptions {
    let mut options = RenderOptions::default();
    options.profile = profile;
    options
}

/// The render of the after tree with `old` and `new` marked as a change.
fn marked_render(next: &Tree, options: &RenderOptions) -> String {
    let html = api::render_tree(next, options).unwrap();
    html.replacen("new", &format!("{DEL}old</del>{INS}new</ins>"), 1)
}

#[test]
fn a_change_in_an_included_file_is_marked_in_its_place() {
    let cases = [
        ("top\n\n{{ f }}\n", format!("<p>top</p>\n<p>{CHANGED}</p>")),
        (
            "top\n\n{{ outer }}\n",
            format!("<p>top</p>\n<p>{CHANGED}</p>"),
        ),
        (
            "- a\n\n  {{ f }}\n",
            format!("<ul>\n  <li>a\n    <p>{CHANGED}</p>\n  </li>\n</ul>"),
        ),
        ("- {{ f }}\n", format!("<ul>\n  <li>{CHANGED}</li>\n</ul>")),
        (
            "> {{ f }}\n",
            format!("<blockquote><p>{CHANGED}</p></blockquote>"),
        ),
        (
            "> a\n>\n> {{ f }}\n",
            format!("<blockquote>\n  <p>a</p>\n  <p>{CHANGED}</p>\n</blockquote>"),
        ),
        (
            ":: t\n: {{ f }}\n",
            format!("<dl>\n  <dt>t</dt>\n  <dd>{CHANGED}</dd>\n</dl>"),
        ),
    ];
    for (source, html) in cases {
        assert_eq!(plain(source), html);
        assert_eq!(diff(source, OLD, NEW, &under(Profile::Article)), html);
        assert!(
            diff(source, OLD, NEW, &roundtrip()).contains(CHANGED),
            "{source}"
        );
    }
}

#[test]
fn a_note_and_a_div_with_the_change_are_replaced() {
    let note = plain("x[^a]\n\n[^a]: y\n\n    {{ f }}\n");
    let (old, next) = note.split_once(&format!("</del>\n{INS}")).unwrap();
    assert!(old.contains("<p>old text<a "), "{note}");
    assert!(next.contains("<p>new text<a "), "{note}");
    let div = |tag: &str, word: &str, end: &str| {
        format!("{tag}\n  <div class=\"x\">\n    <p>{word} text</p>\n  </div>\n{end}")
    };
    assert_eq!(
        plain("::: x\n{{ f }}\n:::\n"),
        format!(
            "{}\n{}",
            div(DEL, "old", "</del>"),
            div(INS, "new", "</ins>")
        )
    );
}

#[test]
fn an_included_block_is_a_sibling_of_the_blocks_around_the_include() {
    let options = RenderOptions::default();
    assert_eq!(
        between(
            &read("a\n\n{{ f }}\n", OLD),
            &read("a\n\nold text\n", OLD),
            &options
        ),
        "<p>a</p>\n<p>old text</p>"
    );
    assert_eq!(
        between(
            &read("> {{ f }}\n", OLD),
            &read("> new text\n", NEW),
            &options
        ),
        format!("<blockquote><p>{CHANGED}</p></blockquote>")
    );
    assert_eq!(
        between(
            &read("top a\n\n{{ f }}\n", OLD),
            &read("top b\n\n{{ f }}\n", NEW),
            &options
        ),
        format!("<p>top {DEL}a</del>{INS}b</ins></p>\n<p>{CHANGED}</p>")
    );
}

#[test]
fn a_profile_without_includes_writes_the_directive_and_no_mark() {
    let snippet = |text| [("f", text)];
    for profile in [Profile::Comment, Profile::Minimal] {
        let options = under(profile);
        assert_eq!(
            diff("top\n\n{{ f }}\n", OLD, NEW, &options),
            "<p>top</p>\n<p>{{ f }}</p>"
        );
        let (old, next) = (snippet("{$a}: x\n"), snippet("{$a}: y\n"));
        assert_eq!(
            diff("{{ $a }}\n\n{{ f }}\n", &old, &next, &options),
            format!("<p>{DEL}x</del>{INS}y</ins></p>\n<p>{{{{ f }}}}</p>")
        );
    }
}

#[test]
fn another_path_to_the_same_blocks_is_no_change() {
    for options in [RenderOptions::default(), roundtrip()] {
        let next = read("top\n\n{{ twin }}\n", NEW);
        assert_eq!(
            between(&read("top\n\n{{ same }}\n", NEW), &next, &options),
            api::render_tree(&next, &options).unwrap()
        );
    }
}

#[test]
fn an_unexpanded_include_is_compared_as_a_block() {
    let source = "top\n\n{{ f }}\n";
    let options = RenderOptions::default();
    let (without, within, empty) = (
        read(source, &[]),
        read(source, NEW),
        read(source, &[("f", "")]),
    );
    let old = |text: &str| format!("{DEL}\n  <p>{text}</p>\n</del>");
    let new = |text: &str| format!("{INS}\n  <p>{text}</p>\n</ins>");
    assert_eq!(
        between(&without, &within, &options),
        format!("<p>top</p>\n{}\n{}", old("{{ f }}"), new("new text"))
    );
    assert_eq!(
        between(&within, &without, &options),
        format!("<p>top</p>\n{}\n{}", old("new text"), new("{{ f }}"))
    );
    assert_eq!(
        between(&empty, &within, &options),
        format!("<p>top</p>\n{}", new("new text"))
    );
    assert_eq!(
        between(&without, &empty, &options),
        format!("<p>top</p>\n{}", old("{{ f }}"))
    );
}

#[test]
fn an_unexpanded_include_stays_on_the_opening_line_of_its_item() {
    let options = RenderOptions::default();
    let lead = |text: &str| format!("<ul>\n  <li>{text}\n  </li>\n</ul>");
    assert_eq!(
        between(
            &read("- {{ f }}\n\n  old\n", &[]),
            &read("- {{ f }}\n\n  new\n", &[]),
            &options
        ),
        lead(&format!(
            "{{{{ f }}}}\n    <p>{DEL}old</del>{INS}new</ins></p>"
        ))
    );
    assert_eq!(
        between(
            &read("- {{ f }}\n", NEW),
            &read("- {{ f }}\n", &[]),
            &options
        ),
        lead(&format!(
            "{INS}{{{{ f }}}}</ins>\n    {DEL}\n      <p>new text</p>\n    </del>"
        ))
    );
    assert_eq!(
        between(
            &read("- a\n", &[]),
            &read("- a\n- {{ f }}\n", &[]),
            &options
        ),
        format!("<ul>\n  <li>a</li>\n  <li>{INS}{{{{ f }}}}</ins></li>\n</ul>")
    );
}

#[test]
fn included_headings_keep_their_ids_and_sections() {
    let html = diff(
        "a </#H>\n\n{{ f }}\n",
        &[("f", "# H\n\nold\n")],
        &[("f", "# H\n\nnew\n")],
        &RenderOptions::default(),
    );
    assert_eq!(
        html,
        format!(
            "<p>a <a href=\"#H\">H</a></p>\n<section id=\"H\">\n  <h1>H</h1>\n  \
             <p>{DEL}old</del>{INS}new</ins></p>\n</section>"
        )
    );
}

#[test]
fn a_definition_is_read_in_its_file() {
    let options = RenderOptions::default();
    let moved = between(
        &read("[x][k]\n\n{{ f }}\n", &[("f", "[k]: /u\n")]),
        &read("[x][k]\n\n[k]: /u\n", &[]),
        &options,
    );
    assert_eq!(
        moved,
        format!("<p>{DEL}[x][k]</del>{INS}<a href=\"/u\">x</a></ins></p>")
    );
    let expansion = diff(
        "{{ f }}\n",
        &[("f", "*[H]: a\n\nH\n\nold\n")],
        &[("f", "*[H]: b\n\nH\n\nnew\n")],
        &options,
    );
    assert!(
        expansion.contains("<abbr title=\"a\">") && expansion.contains("<abbr title=\"b\">"),
        "{expansion}"
    );
}

#[test]
fn roundtrip_writes_each_run_of_definitions_in_one_template() {
    let cases: [(&str, [&str; 2]); 5] = [
        ("new\n\n{{ f }}\n", ["{$a}: x\n\n{$b}: y\n\n*[H]: z\n"; 2]),
        (
            "{$a}: x\n\n{{ f }}\n",
            ["{$b}: y\n\nold\n", "{$b}: y\n\nnew\n"],
        ),
        ("- {{ f }}\n", ["{$a}: x\n\nold\n", "{$a}: x\n\nnew\n"]),
        ("*[H]: a\n\n*[C]: b\n\nH new\n", [""; 2]),
        ("H new\n\n*[H]: a\n\n{$a}: x\n\n*[C]: b\n", [""; 2]),
    ];
    let options = roundtrip();
    for (source, [old, next]) in cases {
        let before = read(&source.replace("new", "old"), &[("f", old)]);
        let after = read(source, &[("f", next)]);
        assert_eq!(
            between(&before, &after, &options),
            marked_render(&after, &options),
            "{source}"
        );
    }
}

#[test]
fn a_deleted_definition_parts_no_template() {
    let options = roundtrip();
    let before = read("{$a}: 1\n\n{$b}: 2\n\n{$c}: 3\n\nold\n", &[]);
    let after = read("{$a}: 1\n\n{$c}: 3\n\nnew\n", &[]);
    assert_eq!(
        between(&before, &after, &options),
        marked_render(&after, &options)
    );
}

#[test]
fn an_include_is_marked_at_every_depth() {
    for depth in [70, 198, 199, 200] {
        let source = format!("{}{{{{ f }}}}\n", "> ".repeat(depth));
        assert!(plain(&source).contains(CHANGED), "{depth}");
    }
}

/// A chain of `files` with `marker` 100 times in each, and `word` in the last.
fn chain(files: usize, marker: &str, word: &str) -> Tree {
    let texts: Vec<_> = (0..files)
        .map(|at| {
            let end = if at + 1 == files {
                word.to_string()
            } else {
                format!("{{{{ f{} }}}}", at + 1)
            };
            (format!("f{at}"), format!("{}{end}\n", marker.repeat(100)))
        })
        .collect();
    let files: Vec<_> = texts
        .iter()
        .map(|(name, text)| (&**name, &**text))
        .collect();
    read("{{ f0 }}\n", &files)
}

#[test]
fn a_long_chain_of_includes_is_written() {
    // A pair at level 400 is replaced whole, as the stack has an end.
    for (files, marker, marked) in [
        (2, "- ", true),
        (2, "- [x] ", true),
        (3, "> ", true),
        (16, "> ", false),
    ] {
        let (old, next) = (chain(files, marker, "old"), chain(files, marker, "new"));
        let html = between(&old, &next, &RenderOptions::default());
        let change = format!("{DEL}old</del>{INS}new</ins>");
        assert_eq!(html.contains(&change), marked, "{files} {marker}");
        assert!(html.contains("old") && html.contains("new"));
        assert!(!html.contains("carve-body"));
    }
}

#[test]
fn a_footnotes_directive_keeps_the_notes_at_its_place() {
    let options = RenderOptions::default();
    for source in [
        "new[^1]\n\n::: footnotes\n:::\n\nb\n\n[^1]: n\n",
        "# H\n\nnew[^1]\n\n::: footnotes Notes\n:::\n\nb\n\n[^1]: n\n",
        "new[^1]\n\n{{ f }}\n\nb\n\n[^1]: n\n",
    ] {
        let files: Files<'_> = &[("f", "::: footnotes\n:::\n")];
        let (before, after) = (
            read(&source.replace("new", "old"), files),
            read(source, files),
        );
        assert_eq!(
            between(&before, &after, &options),
            marked_render(&after, &options),
            "{source}"
        );
    }
}
