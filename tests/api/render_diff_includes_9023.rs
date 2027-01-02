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

#[test]
fn a_snippet_copy_reads_the_file_of_its_definition() {
    // C2-N-092: `[k]` is `/a` in the file of the definition, whatever the file of the use holds.
    let snippet = "{$a}: [x][k] *b [y][z]*\n\n[k]: /a\n";
    let block = "{$a}:\n  - [x][k]\n  - t\n\n[k]: /a\n";
    let files: Files<'_> = &[
        ("f", snippet),
        ("block", block),
        ("outer", "{{ f }}\n\n[z]: /z\n"),
        ("use", "{{ $a }} [x][k] new\n\n[k]: /use\n"),
    ];
    let old: Files<'_> = &[
        ("f", snippet),
        ("block", block),
        ("outer", "{{ f }}\n\n[z]: /z\n"),
        ("use", "{{ $a }} [x][k] old\n\n[k]: /use\n"),
    ];
    for source in [
        "x {{ $a }}\n\nnew\n\n{{ f }}\n",
        "x {{ $a }} new\n\n{{ f }}\n",
        "*{{ $a }}* new\n\n{{ outer }}\n",
        "{{ $a }}\n\nnew\n\n{{ block }}\n",
        "- a\n\n  {{ $a }}\n\n  new\n\n{{ block }}\n",
        "{{ use }}\n\n{$a}: [x][k]\n\n[k]: /doc\n",
        "{{ use }}\n\n{{ outer }}\n",
    ] {
        for options in [RenderOptions::default(), roundtrip()] {
            let before = read(&source.replace("new", "old"), old);
            let after = read(source, files);
            assert_eq!(
                between(&before, &after, &options),
                marked_render(&after, &options),
                "{source}"
            );
        }
    }
}

#[test]
fn a_changed_definition_in_a_file_marks_its_uses() {
    let link = |class: &str| format!("<a href=\"/a\" class=\"{class}\">x</a>");
    let html = diff(
        "{{ f }}\n",
        &[("f", "[x][k]\n\n{.old}\n[k]: /a\n")],
        &[("f", "[x][k]\n\n{.new}\n[k]: /a\n")],
        &RenderOptions::default(),
    );
    let (old, new) = (link("old"), link("new"));
    assert_eq!(html, format!("<p>{DEL}{old}</del>{INS}{new}</ins></p>"));
}

#[test]
fn a_figure_included_twice_has_two_numbers() {
    let figure = |word: &str| {
        let text = format!("![a](b)\n^ Figure #: Same\n\n{word}\n");
        let mut options = RenderOptions::default().parse_options();
        options.positions = true;
        options.includes = Some(Includes::new(Arc::new(move |request: &Request<'_>| {
            Ok(IncludeAnswer::new(text.as_bytes().to_vec(), request.path))
        })));
        api::parse("{{ f }}\n\n{{ f }}\n", &options).unwrap()
    };
    let html = between(&figure("old"), &figure("new"), &RenderOptions::default());
    assert!(
        html.contains("Figure 1: Same") && html.contains("Figure 2: Same"),
        "{html}"
    );
}

#[test]
fn a_footnotes_directive_keeps_the_body_it_had_without_notes() {
    let html = between(
        &read("a\n\n::: footnotes\nold body\n:::\n", &[]),
        &read("a[^1]\n\n::: footnotes\nnew body\n:::\n\n[^1]: n\n", &[]),
        &RenderOptions::default(),
    );
    let deleted =
        format!("{DEL}\n  <div class=\"footnotes\">\n    <p>old body</p>\n  </div>\n</del>");
    let inserted = format!("{INS}\n  <p>new body</p>\n</ins>");
    assert!(html.contains(&format!("{deleted}\n{inserted}")), "{html}");
}

#[test]
fn an_included_footnotes_directive_reads_its_file() {
    let with = "a\n\n::: footnotes\n[x][k]\n:::\n\n[k]: /a\n";
    let source = "p[^1]\n\n[^1]: n\n\n{{ f }}\n";
    for (old, next, tag) in [("a\n", with, INS), (with, "a\n", DEL)] {
        let html = diff(
            source,
            &[("f", old)],
            &[("f", next)],
            &RenderOptions::default(),
        );
        let body = format!("{tag}\n  <p><a href=\"/a\">x</a></p>\n");
        assert!(html.contains(&body), "{html}");
    }
}

#[test]
fn visible_hard_breaks_before_a_comment_are_kept() {
    let html = between(
        &read("- old\n", &[]),
        &read("- \\\n  \\\n  {% c %}\n", &[]),
        &RenderOptions::default(),
    );
    assert!(html.contains(&format!("{DEL}old</del>{INS}<br>")), "{html}");
}

#[test]
fn a_changed_numbered_caption_keeps_its_number() {
    let figure = |text: &str| format!("![a](b)\n^ Figure #: {text}\n");
    for (before, after, number) in [
        (figure("old"), figure("new"), 1),
        (
            figure("A") + "\n" + &figure("old"),
            figure("A") + "\n" + &figure("new"),
            2,
        ),
    ] {
        let html = between(
            &read(&before, &[]),
            &read(&after, &[]),
            &RenderOptions::default(),
        );
        let caption = format!("Figure {number}: {DEL}old</del>{INS}new</ins>");
        assert!(html.contains(&caption), "{html}");
    }
}

#[test]
fn a_snippet_copy_with_no_change_stays_unmarked_beside_a_new_definition() {
    let source = "{$a}: [x][k]\n\np {{ $a }}\n\n{{ g }}\n";
    for options in [RenderOptions::default(), roundtrip()] {
        let next: Files<'_> = &[("g", "t\n\n[k]: /g\n")];
        let html = diff(source, &[("g", "t\n")], next, &options);
        assert_eq!(
            html,
            api::render_tree(&read(source, next), &options).unwrap()
        );
    }
}

#[test]
fn a_snippet_copy_reads_its_file_where_the_profile_writes_no_include() {
    let files: Files<'_> = &[("f", "{$a}: [x][k]\n\n[k]: /a\n")];
    let options = under(Profile::Comment);
    let source = "{{ $a }}\n\nnew\n\n{{ f }}\n";
    let after = read(source, files);
    assert_eq!(
        between(
            &read(&source.replace("new", "old"), files),
            &after,
            &options
        ),
        marked_render(&after, &options)
    );
}

#[test]
fn a_snippet_that_moves_to_another_file_marks_its_copies() {
    let snippet = |key: &str| format!("{{$a}}: [x][k]\n\n[k]: /{key}\n");
    let html = diff(
        "{{ $a }}\n\n{{ f }}\n\n{{ g }}\n",
        &[("f", &snippet("a")), ("g", "[k]: /b\n")],
        &[("f", "[k]: /a\n"), ("g", &snippet("b"))],
        &RenderOptions::default(),
    );
    let link = |key: &str| format!("<a href=\"/{key}\">x</a>");
    let (old, next) = (link("a"), link("b"));
    assert_eq!(html, format!("<p>{DEL}{old}</del>{INS}{next}</ins></p>"));
}

#[test]
fn a_snippet_whose_file_moves_into_another_file_marks_its_copies() {
    let link = "{$a}: [x][k]\n";
    let old: Files<'_> = &[
        ("p", "[k]: /p\n\n{{ q }}\n\n{{ c }}\n"),
        ("q", "[k]: /q\n"),
        ("c", link),
    ];
    let next: Files<'_> = &[
        ("p", "[k]: /p\n"),
        ("q", "[k]: /q\n\n{{ c }}\n"),
        ("c", link),
    ];
    for options in [RenderOptions::default(), roundtrip()] {
        let html = between(
            &read("{{ p }}\n\nU {{ $a }}\n", old),
            &read("{{ p }}\n\n{{ q }}\n\nU {{ $a }}\n", next),
            &options,
        );
        assert!(html.contains(DEL) && html.contains("href=\"/p\""), "{html}");
        assert!(html.contains(INS) && html.contains("href=\"/q\""), "{html}");
    }
}

/// A definition of `/x` with a class that tells the file it stands in.
fn defined(class: &str) -> String {
    format!("\n{{.{class}}}\n[k]: /x\n")
}

#[test]
fn a_reference_that_moves_to_another_file_is_marked() {
    let options = RenderOptions::default();
    let link = |class: &str| format!("<a href=\"/x\" class=\"{class}\">x</a>");
    for prefix in ["", "> "] {
        for (here, there) in [("doc", "file"), ("same", "same")] {
            let source = |used: bool| {
                let block = if used {
                    format!("{prefix}[x][k]\n{}\n", prefix.trim_end())
                } else {
                    String::new()
                };
                format!("{block}{prefix}{{{{ f }}}}\n{}", defined(here))
            };
            let file = |used: bool| [if used { "[x][k]\n" } else { "" }, &defined(there)].concat();
            let trees = [true, false].map(|outside| {
                let text = file(!outside);
                read(&source(outside), &[("f", text.as_str())])
            });
            let [outside, inside] = &trees;
            for (old, next, was, is) in [
                (outside, inside, here, there),
                (inside, outside, there, here),
            ] {
                let html = between(old, next, &options);
                if was == is {
                    assert_eq!(html, api::render_tree(next, &options).unwrap());
                } else {
                    let (old, new) = (link(was), link(is));
                    let marked = format!("<p>{DEL}{old}</del>{INS}{new}</ins></p>");
                    assert!(html.contains(&marked), "{html}");
                }
            }
        }
    }
}

#[test]
fn a_reference_that_gets_a_file_around_its_own_is_marked() {
    let (user, wide) = ("[x][k]\n", defined("wide"));
    let html = between(
        &read(
            &format!("{{{{ g }}}}\n\n{{{{ f }}}}\n{}", defined("doc")),
            &[("f", &wide), ("g", user)],
        ),
        &read(
            &format!("{{{{ f }}}}\n{}", defined("doc")),
            &[("f", &format!("{{{{ g }}}}\n{wide}")), ("g", user)],
        ),
        &RenderOptions::default(),
    );
    let link = |class: &str| format!("<a href=\"/x\" class=\"{class}\">x</a>");
    let (old, new) = (link("doc"), link("wide"));
    assert_eq!(html, format!("<p>{DEL}{old}</del>{INS}{new}</ins></p>"));
}

#[test]
fn a_changed_definition_marks_an_image_and_a_caption() {
    let options = RenderOptions::default();
    let image = |class: &str| format!("<img src=\"/x\" alt=\"x\" class=\"{class}\">");
    let figure = |class: &str| {
        format!(
            "  <figure>\n    {}\n    <figcaption>c</figcaption>\n  </figure>",
            image(class)
        )
    };
    let whole = |old: String, new: String| format!("{DEL}\n{old}\n</del>\n{INS}\n{new}\n</ins>");
    let link = |class: &str| format!("<a href=\"/x\" class=\"{class}\">x</a>");
    let caption = format!("caption>{DEL}{}</del>{INS}{}</ins></", link("a"), link("b"));
    let cases = [
        (
            "![x][k]\n",
            whole(format!("  {}", image("a")), format!("  {}", image("b"))),
        ),
        ("![x][k]\n^ c\n", whole(figure("a"), figure("b"))),
        ("![y](/y)\n^ [x][k]\n", caption.clone()),
        ("> q\n^ [x][k]\n", caption.clone()),
        ("| a |\n^ [x][k]\n", caption),
    ];
    for (block, expected) in cases {
        let text = |class: &str| [block, &defined(class)].concat();
        let (old, next) = (text("a"), text("b"));
        let included = diff("{{ f }}\n", &[("f", &old)], &[("f", &next)], &options);
        let own = between(&read(&old, &[]), &read(&next, &[]), &options);
        assert!(included.contains(&expected), "{block}{included}");
        assert!(own.contains(&expected), "{block}{own}");
    }
}

#[test]
fn a_footnotes_directive_shows_the_title_it_had_without_notes() {
    let titled = |title: &str, note: &str, end: &str| {
        let text = format!("a{note}\n\n::: footnotes{title}\n:::\n{end}");
        read(&text, &[])
    };
    let next = titled(" \"New\"", "[^1]", "\n[^1]: n\n");
    let html = between(
        &titled(" \"Old\"", "", ""),
        &next,
        &RenderOptions::default(),
    );
    let deleted = format!(
        "{DEL}\n  <div class=\"footnotes\">\n    <p class=\"admonition-title\">Old</p>\n  </div>\n</del>\n{INS}\n  <section"
    );
    assert!(html.contains(&deleted), "{html}");
    // Nothing of a directive without content is lost.
    let bare = between(&titled("", "", ""), &next, &RenderOptions::default());
    assert!(!bare.contains("<del"), "{bare}");
}

#[test]
fn a_footnotes_directive_shows_the_body_whose_definition_changed() {
    let page = |note: &str, class: &str| {
        let text = format!("a{note}\n\n::: footnotes\n[x][k]\n:::\n{}", defined(class));
        read(&format!("{text}\n[^1]: n\n"), &[])
    };
    let options = RenderOptions::default();
    let html = between(&page("", "a"), &page("[^1]", "b"), &options);
    assert!(
        html.contains("class=\"a\"") && html.contains("class=\"b\""),
        "{html}"
    );
}

/// The diff of two sources, which is the same where a file holds the whole source.
fn whole(old: &str, next: &str) -> String {
    let options = RenderOptions::default();
    let html = between(&read(old, &[]), &read(next, &[]), &options);
    let included = diff("{{ f }}\n", &[("f", old)], &[("f", next)], &options);
    assert_eq!(included, html);
    html
}

#[test]
fn a_quote_that_holds_an_image_keeps_its_caption() {
    let options = RenderOptions::default();
    let marked = format!("<figcaption>{DEL}old</del>{INS}new</ins></figcaption>");
    for block in ["![a](/x)", "{{ i }}", "![a](/x)\n> ^ in"] {
        let files: Files<'_> = &[("i", "![a](/x)\n")];
        let text = |caption: &str| read(&format!("> {block}\n^ {caption}\n"), files);
        let (old, next) = (text("old"), text("new"));
        let html = api::render_tree(&next, &options).unwrap();
        let expected = html.replace("<figcaption>new</figcaption>", &marked);
        assert_eq!(between(&old, &next, &options), expected);
    }
}

#[test]
fn a_changed_target_text_marks_its_cross_references() {
    let change = |old: &str, new: &str| {
        format!("{DEL}<a href=\"#x\">{old}</a></del>{INS}<a href=\"#x\">{new}</a></ins>")
    };
    let html = whole("{#x}\n= Old\n\n</#x> a\n", "{#x}\n= New\n\n</#x> a\n");
    assert!(
        html.contains(&format!("<p>{} a</p>", change("Old", "New"))),
        "{html}"
    );
    let figure = "{#x}\n![a](/x)\n^ Figure #: F\n\n</#x>\n";
    let html = whole(figure, &format!("![b](/b)\n^ Figure #: G\n\n{figure}"));
    let marked = change("Figure 1", "Figure 2");
    assert!(html.contains(&format!("<p>{marked}</p>")), "{html}");
}

#[test]
fn a_footnotes_directive_that_places_no_notes_keeps_its_element() {
    let text = |title: &str| {
        format!("a[^1]\n\n::: footnotes\n:::\n\n::: footnotes \"{title}\"\nb[^1]\n:::\n\n[^1]: n\n")
    };
    let html = whole(&text("Old"), &text("New"));
    for (tag, title) in [(DEL, "Old"), (INS, "New")] {
        let element = format!(
            "{tag}\n  <div class=\"footnotes\">\n    <p class=\"admonition-title\">{title}</p>\n    <p>b<a "
        );
        assert!(html.contains(&element), "{html}");
    }
}

#[test]
fn a_footnotes_directive_that_loses_its_notes_shows_its_title_once() {
    let text = |note: &str, title: &str, body: &str| {
        format!("a{note}\n\n::: footnotes \"{title}\"\n{body}\n:::\n\n[^1]: n\n")
    };
    let same = whole(&text("[^1]", "Old", "b"), &text("", "Old", "b"));
    assert!(
        same.contains(&format!("{INS}\n  <div class=\"footnotes\">")),
        "{same}"
    );
    let html = whole(&text("[^1]", "Old", "b"), &text("", "New", "c"));
    assert_eq!(html.matches(">Old<").count(), 1, "{html}");
    assert!(
        html.contains(&format!("{DEL}\n  <p>b</p>\n</del>\n{DEL}\n  <section ")),
        "{html}"
    );
    let added = format!(
        "{INS}\n  <div class=\"footnotes\">\n    <p class=\"admonition-title\">New</p>\n    <p>c</p>\n  </div>\n</ins>"
    );
    assert!(html.ends_with(&added), "{html}");
}

#[test]
fn a_caption_of_two_paragraphs_keeps_both() {
    let options = RenderOptions::default();
    let tree = |title: &str| {
        let parsed = read(
            &format!("{{#x}}\n= {title}\n\n![a](/x)\n^ c\n\n</#x>\n"),
            &[],
        );
        let mut doc: serde_json::Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
        let blocks = doc["children"].as_array_mut().unwrap();
        let reference = blocks.pop().unwrap();
        let caption = blocks[1]["caption"]["children"].as_array_mut().unwrap();
        caption.push(reference);
        api::decode_tree(&doc.to_string(), &api::TreeReadOptions::default()).unwrap()
    };
    let html = between(&tree("Old"), &tree("New"), &options);
    for (tag, title) in [(DEL, "Old"), (INS, "New")] {
        let text = html.split(tag).nth(2).unwrap();
        assert!(
            text.contains('c') && text.contains(&format!(">{title}</a>")),
            "{html}"
        );
    }
}

#[test]
fn raw_html_in_the_caption_of_a_quote_ends_no_quote() {
    let mut options = RenderOptions::default();
    options.raw_html = true;
    let text = |word: &str| format!("> {word}\n^ c `<blockquote>hey</blockquote>`{{=html}} d\n");
    let html = between(&read(&text("old"), &[]), &read(&text("new"), &[]), &options);
    let caption = "<figcaption>c <blockquote>hey</blockquote> d</figcaption>";
    assert!(html.contains(caption), "{html}");
    assert!(
        html.contains(&format!("<p>{DEL}old</del>{INS}new</ins></p>")),
        "{html}"
    );
}

#[test]
fn a_cross_reference_without_its_resolution_is_marked() {
    let tree = |title: &str| {
        let parsed = read(&format!("{{#x}}\n= {title}\n\n</#x>\n"), &[]);
        let json = api::encode_tree(&parsed).replace("\"href\":\"#x\",", "");
        api::decode_tree(&json, &api::TreeReadOptions::default()).unwrap()
    };
    let html = between(&tree("Old"), &tree("New"), &RenderOptions::default());
    assert!(
        html.contains(">Old</a></del>") && html.contains(">New</a></ins>"),
        "{html}"
    );
}

#[test]
fn a_footnotes_directive_behind_a_new_one_shows_its_title_once() {
    let text = |title: &str| format!("a\n\n::: footnotes \"{title}\"\nb[^1]\n:::\n\n[^1]: n\n");
    let html = whole(
        &text("Old"),
        &format!("::: footnotes \"One\"\n:::\n\n{}", text("New")),
    );
    assert_eq!(html.matches(">Old<").count(), 1, "{html}");
    assert_eq!(html.matches(">New<").count(), 1, "{html}");
}

#[test]
fn a_cross_reference_reads_the_first_target_of_its_id() {
    let text = |title: &str| format!("{{#x}}\n= {title}\n\n> {{#x}}\n> = Two\n>\n> </#x>\n");
    let html = whole(&text("Old"), &text("New"));
    assert!(
        html.contains(">Old</a></del>") && html.contains(">New</a></ins>"),
        "{html}"
    );
}

#[test]
fn an_equal_caption_of_two_paragraphs_has_no_mark() {
    let tree = |title: &str, word: &str| {
        let text = format!("{{#x}}\n= {title}\n\n{{#y}}\n= Same\n\n> {word}\n^ c </#y>\n");
        let mut doc: serde_json::Value =
            serde_json::from_str(&api::encode_tree(&read(&text, &[]))).unwrap();
        let caption = doc["children"][2]["caption"]["children"]
            .as_array_mut()
            .unwrap();
        caption.push(caption[0].clone());
        let json = doc
            .to_string()
            .replace("\"href\":\"#y\",", "")
            .replace(",\"href\":\"#y\"", "");
        assert!(!json.contains("#y"), "{json}");
        api::decode_tree(&json, &api::TreeReadOptions::default()).unwrap()
    };
    let html = between(
        &tree("Old", "q"),
        &tree("New", "r"),
        &RenderOptions::default(),
    );
    let caption = html.split("<figcaption>").nth(1).unwrap();
    assert!(
        !caption
            .split("</figcaption>")
            .next()
            .unwrap()
            .contains("carve-diff"),
        "{html}"
    );
}

#[test]
fn a_note_number_in_a_caption_of_two_paragraphs_is_marked() {
    let tree = |word: &str| {
        let parsed = read(&format!("> {word}\n^ c[^2]\n\n[^1]: n\n\n[^2]: m\n"), &[]);
        let mut doc: serde_json::Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
        let caption = doc["children"][0]["caption"]["children"]
            .as_array_mut()
            .unwrap();
        caption.push(
            serde_json::json!({"type": "paragraph", "children": [{"type": "text", "value": "d"}]}),
        );
        api::decode_tree(&doc.to_string(), &api::TreeReadOptions::default()).unwrap()
    };
    let html = between(&tree("q[^1]"), &tree("q"), &RenderOptions::default());
    let caption = html.split("<figcaption>").nth(1).unwrap();
    let caption = caption.split("</figcaption>").next().unwrap();
    assert!(
        caption.contains(DEL) && caption.contains("<sup>2</sup>"),
        "{html}"
    );
    assert!(
        caption.contains(INS) && caption.contains("<sup>1</sup>"),
        "{html}"
    );
}

#[test]
fn deleted_text_that_reads_like_an_attribute_is_kept() {
    let html = whole("x `a id=\"x\"`\n", "x `a id=\"y\"`\n");
    assert!(html.contains("<code>a id=\"x\"</code></del>"), "{html}");
    assert!(html.contains("<code>a id=\"y\"</code></ins>"), "{html}");
}

#[test]
fn a_deleted_value_that_reads_like_an_attribute_keeps_the_next_one() {
    let html = whole("a ![b id=](/x){.c title=\"t\"} z\n", "a z\n");
    assert!(
        html.contains("alt=\"b id=\"") && html.contains("class=\"c\""),
        "{html}"
    );
}

#[test]
fn a_changed_code_block_that_is_a_whole_caption_keeps_both_sides() {
    let options = RenderOptions::default();
    let code = |text: &str| serde_json::json!({"type": "code_block", "value": text});
    let words = |text: &str| serde_json::json!({"type": "paragraph", "children": [{"type": "text", "value": text}]});
    for block in ["> q", "![a](/x)", "| a |"] {
        let tree = |caption: serde_json::Value| {
            let parsed = read("{{ f }}\n", &[("f", &format!("{block}\n^ c\n"))]);
            let mut doc: serde_json::Value =
                serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
            doc["children"][0]["children"][0]["caption"]["children"] = serde_json::json!([caption]);
            api::decode_tree(&doc.to_string(), &api::TreeReadOptions::default()).unwrap()
        };
        for (old, next) in [
            (code("old\n"), code("new\n")),
            (words("old"), code("new\n")),
            (code("old\n"), words("new")),
        ] {
            let html = between(&tree(old), &tree(next), &options);
            let caption = html.split("caption>").nth(1).unwrap();
            let (deleted, inserted) = caption.split_once(INS).unwrap();
            assert!(deleted.contains(DEL) && deleted.contains("old"), "{html}");
            assert!(inserted.contains("new"), "{html}");
        }
    }
}

#[test]
fn a_changed_caption_keeps_the_carrier_of_its_number_under_roundtrip() {
    let number = "<span data-carve-caption-number>1</span>";
    for (block, caption) in [
        ("![a](/x)", "Figure #: "),
        ("> q\n>\n> r", "Figure #: "),
        ("| a |", "Table #: "),
    ] {
        let text = |word: &str| format!("{block}\n^ {caption}{word}\n");
        let (old, next) = (text("old"), text("new"));
        let (old, next): (Files<'_>, Files<'_>) = (&[("f", &old)], &[("f", &next)]);
        let html = diff("{{ f }}\n", old, next, &roundtrip());
        assert_eq!(html, marked_render(&read("{{ f }}\n", next), &roundtrip()));
        assert!(html.contains(number), "{html}");
    }
    let old = "![a](/x)\n^ c\n";
    let next = "![a](/x)\n^ Figure #: c\n";
    for (old, next, tag) in [(old, next, INS), (next, old, DEL)] {
        let html = diff("{{ f }}\n", &[("f", old)], &[("f", next)], &roundtrip());
        assert_eq!(html.contains(number), tag == INS, "{html}");
    }
}
