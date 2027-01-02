//! C2-N-054, C2-N-055, C2-N-092: a heading title that an extension copies out of its file resolves as in that file, and
//! a finding of the copy names it (C2-N-063). Port of carve-js `test/include-copied-title.test.ts` (carve#8925).

use carve::api::extensions::{self as ext, Bundle};
use carve::api::{
    Carve, DocumentTransform, Entry, Error, Extension, ExtensionDeclaration, IncludeAnswer, Input,
    ParseOptions, RenderOptions, Tree, TreeReadOptions, decode_tree, encode_tree,
};
use carve::include::{Cause, Includes, Request};
use carve::options::{Profile, UrlPolicy};
use serde_json::{Value, json};
use std::sync::Arc;

pub type Files = &'static [(&'static str, &'static str)];

const PAGE: (&str, &str) = ("part.crv", "= Hi ![A][r]\n\n[r]: /local\n");
const PART: Files = &[PAGE];
const INCLUDE: &str = "{{ part.crv }}\n";
const PLACED: &str = "::: toc\n:::\n\n";
const REFERRED: &str = "See </#Hi-A>.\n\n";

pub fn includes(files: Files) -> Includes {
    Includes::new(Arc::new(move |request: &Request<'_>| {
        files
            .iter()
            .find(|(name, _)| *name == request.path)
            .map(|(name, text)| IncludeAnswer::new(text.as_bytes().to_vec(), (*name).to_string()))
            .ok_or(Cause::NotFound)
    }))
}

pub fn host(bundles: Vec<Bundle>) -> Carve {
    let mut host = Carve::new();
    for bundle in bundles {
        host.register(bundle).unwrap();
    }
    host
}

pub fn toc() -> Bundle {
    ext::table_of_contents(ext::TableOfContentsOptions::default())
}

fn placement() -> Bundle {
    ext::toc_placement(ext::TocPlacementOptions::default())
}

pub fn numbers() -> Bundle {
    ext::heading_numbers(ext::HeadingNumbersOptions::default())
}

pub fn details() -> Bundle {
    ext::details(ext::DetailsOptions::default())
}

fn spoiler() -> Bundle {
    ext::spoiler(ext::SpoilerOptions::default())
}

/// Each extension that copies a title, with what stands before the heading.
fn copies() -> Vec<(&'static str, Carve)> {
    let mut bottom = ext::TableOfContentsOptions::default();
    bottom.position = ext::Position::Bottom;
    let mut titles = ext::HeadingNumbersOptions::default();
    titles.crossref = ext::CrossrefStyle::Title;
    let permalinks = ext::heading_permalinks(ext::HeadingPermalinksOptions::default());
    [
        ("", toc()),
        ("", ext::table_of_contents(bottom)),
        ("", toc().without_renderers()),
        (PLACED, placement()),
        (PLACED, placement().without_renderers()),
        (REFERRED, numbers()),
        (REFERRED, ext::heading_numbers(titles)),
        (REFERRED, permalinks),
    ]
    .map(|(lead, bundle)| (lead, host(vec![bundle])))
    .into()
}

fn options(files: Files) -> RenderOptions {
    let mut options = RenderOptions::default();
    options.includes = Some(includes(files));
    options
}

fn https(files: Files) -> RenderOptions {
    let mut options = options(files);
    options.url_policy = UrlPolicy::Allow(vec!["https".into()]);
    options
}

pub fn images(html: &str) -> Vec<String> {
    html.split("<img src=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_string)
        .collect()
}

fn entries(html: &str) -> &str {
    html.split("</nav>").next().unwrap_or_default()
}

pub fn rendered(host: &Carve, source: &str, files: Files) -> String {
    let result = host.render_with_diagnostics(source, &options(files));
    let result = result.unwrap();
    let failed = |entry: &&Entry| entry.code == "extension-transform-failed";
    assert_eq!(result.diagnostics.iter().find(failed), None);
    result.html
}

/// File, include chain and covered text of each denied destination.
fn denied<'s>(
    host: &Carve,
    source: impl Into<Input<'s>>,
    top: &str,
    files: Files,
) -> Vec<(Value, Value, String)> {
    let result = host.render_with_diagnostics(source, &https(files)).unwrap();
    result
        .diagnostics
        .iter()
        .map(|entry| serde_json::to_value(entry).unwrap())
        .filter(|entry| entry["code"] == "destination-denied")
        .map(|entry| {
            let text = match entry["file"].as_str() {
                Some(file) => files.iter().find(|(name, _)| *name == file).unwrap().1,
                None => top,
            };
            let at = |key: &str| usize::try_from(entry["range"][key].as_u64().unwrap()).unwrap();
            let covered = text[at("startOffset")..at("endOffset")].to_string();
            (entry["file"].clone(), sites(&entry["includedBy"]), covered)
        })
        .collect()
}

/// The file and the offsets of each include in a chain.
fn sites(chain: &Value) -> Value {
    let sites = chain.as_array().into_iter().flatten();
    sites
        .map(|site| {
            let range = &site["range"];
            json!([site["file"], range["startOffset"], range["endOffset"]])
        })
        .collect()
}

#[test]
fn a_reference_resolves_in_the_file_of_the_heading() {
    for (lead, host) in copies() {
        for outer in ["[r]: /outer\n\n", ""] {
            let html = rendered(&host, &format!("{outer}{lead}{INCLUDE}"), PART);
            assert_eq!(images(&html), ["/local", "/local"], "{html}");
        }
    }
}

#[test]
fn a_title_in_the_body_of_a_placed_table_resolves_in_its_file() {
    let source = "[r]: /outer\n\n::: toc\nSee </#Hi-A>.\n:::\n\n{{ part.crv }}\n";
    let html = rendered(&host(vec![numbers(), placement()]), source, PART);
    assert_eq!(images(&html), ["/local"; 3], "{html}");
}

#[test]
fn an_include_that_a_transform_moves_keeps_its_place_in_the_count() {
    let files: Files = &[PAGE, ("x", "Text ![B][r]\n\n[r]: /x\n")];
    for lead in [
        "::: toc\n{{ x }}\n:::\n\n",
        "::: toc\n::: toc\n{{ x }}\n:::\n\n{{ x }}\n:::\n\n",
        "::: details [T]\n{{ x }}\n:::\n\n",
        "::: spoiler [T]\n{{ x }}\n:::\n\n",
    ] {
        let source = format!("[r]: /outer\n\n{lead}{REFERRED}{INCLUDE}");
        let orders = [
            [placement(), numbers(), toc(), details(), spoiler()],
            [spoiler(), details(), toc(), numbers(), placement()],
        ];
        for bundles in orders {
            let html = rendered(&host(bundles.into()), &source, files);
            let images = images(&html);
            assert!(
                images.iter().filter(|src| *src == "/local").count() >= 3,
                "{html}"
            );
            assert!(!images.iter().any(|src| src == "/outer"), "{html}");
        }
    }
}

/// Removes the first include.
struct Drop;

impl DocumentTransform for Drop {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut view: Value = serde_json::from_str(&encode_tree(&view)).unwrap();
        let children = view["children"].as_array_mut().unwrap();
        let first = children.iter().position(|node| node["type"] == "include");
        children.remove(first.unwrap());
        decode_tree(&view.to_string(), &TreeReadOptions::default())
    }
}

#[test]
fn a_copy_keeps_its_file_when_another_include_goes() {
    let files: Files = &[PAGE, ("x", "[r]: /x\n")];
    for (lead, mut host) in copies() {
        host.register_extension(
            Extension::new(ExtensionDeclaration::new("x.drop", "1")).with_transform(Drop),
        )
        .unwrap();
        let source = format!("[r]: /outer\n\n{lead}{{{{ x }}}}\n\n{INCLUDE}");
        let html = rendered(&host, &source, files);
        assert_eq!(images(&html), ["/local", "/local"], "{html}");
    }
}

#[test]
fn a_title_in_an_include_of_a_claimed_body_resolves_in_its_file() {
    let source = "[r]: /outer\n\n::: details [T]\n{{ part.crv }}\n:::\n\nSee </#Hi-A>.\n";
    let html = rendered(&host(vec![details(), numbers()]), source, PART);
    assert_eq!(images(&html), ["/local", "/local"], "{html}");
}

#[test]
fn a_reference_falls_back_to_the_files_further_out() {
    let files: Files = &[
        ("mid", "{{ deep }}\n\n[r]: /mid\n[s]: /mid-s\n"),
        ("deep", "= Hi ![A][r]![A][s]![A][t]\n\n[r]: /deep\n"),
    ];
    for (lead, host) in copies() {
        let lead = lead.replace("Hi-A", "Hi-AAA");
        let source = format!("[r]: /outer\n[s]: /outer\n[t]: /top\n\n{lead}{{{{ mid }}}}\n");
        let html = rendered(&host, &source, files);
        let expected = ["/deep", "/mid-s", "/top"].repeat(2);
        assert_eq!(images(&html), expected, "{html}");
    }
}

#[test]
fn a_tree_and_a_diff_resolve_it_too() {
    for (lead, host) in copies() {
        let mut parse = ParseOptions::default();
        parse.includes = Some(includes(PART));
        let source = format!("[r]: /outer\n\n{lead}{INCLUDE}");
        let tree = host.parse(source.as_str(), &parse).unwrap();
        let html = host.render_tree(&tree, &RenderOptions::default()).unwrap();
        assert_eq!(images(&html), ["/local", "/local"], "{html}");
        let html = host
            .render_diff(&tree, &tree, &RenderOptions::default())
            .unwrap();
        assert_eq!(images(&html), ["/local", "/local"], "{html}");
    }
}

#[test]
fn an_include_before_another_changes_only_itself_in_a_diff() {
    let files: Files = &[
        PAGE,
        ("x", "para x ![B][r]\n\n[r]: /x\n"),
        ("q", "plain ![Q][r]\n\n[r]: /q\n"),
    ];
    let permalinks = || ext::heading_permalinks(ext::HeadingPermalinksOptions::default());
    for bundle in [toc, placement, numbers, permalinks] {
        let host = host(vec![bundle()]);
        let mut parse = ParseOptions::default();
        parse.includes = Some(includes(files));
        for (rest, sources) in [
            ("{{ q }}\n\nend\n", vec!["/q"]),
            ("{{ part.crv }}\n", vec!["/local"]),
            ("::: toc\n:::\n\n{{ part.crv }}\n", vec!["/local"]),
            ("See </#Hi-A>.\n\n{{ part.crv }}\n", vec!["/local"]),
        ] {
            let side = |lead: &str| {
                let source = format!("[r]: /outer\n\n{lead}{rest}");
                host.parse(source.as_str(), &parse).unwrap()
            };
            let (short, long) = (side(""), side("{{ x }}\n\n"));
            let options = RenderOptions::default();
            let same = images(&host.render_tree(&short, &options).unwrap());
            assert!(same.iter().all(|src| *src == sources[0]), "{same:?}");
            for (before, after, mark) in [(&short, &long, "ins"), (&long, &short, "del")] {
                let html = host.render_diff(before, after, &options).unwrap();
                let marks = html.matches("<ins").count() + html.matches("<del").count();
                assert_eq!(marks, 1, "{html}");
                assert!(
                    html.contains(&format!("<{mark} class=\"carve-diff\">\n  <p>para x")),
                    "{html}"
                );
                let images = images(&html);
                assert_eq!(images.len(), same.len() + 1, "{html}");
                let others = images.iter().filter(|src| *src != "/x");
                assert!(others.eq(&same), "{html}");
            }
        }
    }
}

#[test]
fn a_changed_title_keeps_the_files_of_its_copies_in_a_diff() {
    let old: Files = &[
        ("mid", "{{ deep }}\n\n[s]: /mid\n"),
        ("deep", "{#h}\n= Hi *b ![A][r]* ![A][s]\n\n[r]: /local\n"),
    ];
    let next: Files = &[
        ("mid", "{{ deep }}\n\n[s]: /mid\n"),
        ("deep", "{#h}\n= Hello *c ![A][r]* ![A][s]\n\n[r]: /local\n"),
    ];
    for (lead, host) in copies() {
        let lead = lead.replace("Hi-A", "h");
        let side = |files: Files| {
            let mut parse = ParseOptions::default();
            parse.includes = Some(includes(files));
            let source = format!("[r]: /outer\n[s]: /outer\n\n{lead}{{{{ mid }}}}\n");
            host.parse(source.as_str(), &parse).unwrap()
        };
        let html = host
            .render_diff(&side(old), &side(next), &RenderOptions::default())
            .unwrap();
        let images = images(&html);
        assert!(images.len() >= 4, "{html}");
        assert!(!images.iter().any(|src| src == "/outer"), "{html}");
    }
}

#[test]
fn a_diff_under_a_profile_writes_no_include_twice() {
    let mut parse = ParseOptions::default();
    parse.includes = Some(includes(PART));
    let host = host(vec![numbers()]);
    for profile in [Profile::Full, Profile::Article, Profile::Comment] {
        let mut options = RenderOptions::default();
        options.profile = profile;
        let side = |end: &str| {
            let source = format!("[r]: /outer\n\n{REFERRED}{INCLUDE}\n{end}");
            host.parse(source.as_str(), &parse).unwrap()
        };
        let (old, next) = (side(""), side("end\n"));
        let html = host.render_diff(&old, &next, &options).unwrap();
        let whole = host.render_tree(&next, &options).unwrap();
        let count = |html: &str| html.matches("{{").count();
        assert_eq!(count(&html), count(&whole), "{html}\n{whole}");
        assert_eq!(images(&html), images(&whole), "{html}\n{whole}");
    }
}

#[test]
fn a_copy_that_reads_another_definition_is_marked_in_a_diff() {
    let side = |files: Files, source: &str| {
        let mut parse = ParseOptions::default();
        parse.includes = Some(includes(files));
        host(vec![toc()]).parse(source, &parse).unwrap()
    };
    let old = side(&[], "[r]: /u\n\n= Hi ![A][r]\n");
    let files: Files = &[("p", "= Hi ![A][r]\n\n{.big}\n[r]: /u\n")];
    let next = side(files, "[r]: /u\n\n{{ p }}\n");
    let html = host(vec![toc()])
        .render_diff(&old, &next, &RenderOptions::default())
        .unwrap();
    let (nav, _) = html.split_once("<h1").unwrap();
    assert!(
        nav.contains("<ins") && nav.contains("class=\"big\""),
        "{html}"
    );
}

/// Builds the view again from its JSON and adds a paragraph.
struct Rebuild;

impl DocumentTransform for Rebuild {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut view: Value = serde_json::from_str(&encode_tree(&view)).unwrap();
        let more = json!({"type": "paragraph", "children": [{"type": "text", "value": "more"}]});
        let children = view["children"].as_array_mut().unwrap();
        children.push(more);
        decode_tree(&view.to_string(), &TreeReadOptions::default())
    }
}

#[test]
fn a_later_transform_keeps_the_file_of_a_copy() {
    for (lead, mut host) in copies() {
        host.register_extension(
            Extension::new(ExtensionDeclaration::new("x.rebuild", "1")).with_transform(Rebuild),
        )
        .unwrap();
        let html = rendered(&host, &format!("[r]: /outer\n\n{lead}{INCLUDE}"), PART);
        assert!(html.contains("more"), "{html}");
        assert_eq!(images(&html), ["/local", "/local"], "{html}");
    }
}

#[test]
fn a_finding_of_the_copy_names_the_file_of_its_range() {
    let files: Files = &[("p", "ü\n\n= Hi ![A](file:pic)\n")];
    for (lead, host) in copies() {
        let source = format!("{lead}{{{{ p }}}}\n");
        let at = lead.len();
        let entry = (json!("p"), json!([[null, at, at + 7]]), "file:pic".into());
        assert_eq!(
            denied(&host, source.as_str(), &source, files),
            vec![entry; 2],
            "{source}"
        );
    }
}

#[test]
fn the_chain_of_the_heading_is_that_of_the_copy() {
    let nested: Files = &[("mid", "{{ deep }}\n"), ("deep", "= Hi ![A](file:x)\n")];
    let source = "{{ mid }}\n";
    let chain = json!([[null, 0, 9], ["mid", 0, 10]]);
    assert_eq!(
        denied(&host(vec![toc()]), source, source, nested),
        vec![(json!("deep"), chain, "file:x".into()); 2]
    );
    let twice: Files = &[("p", "See </#Hi-A>.\n\n= Hi ![A](file:x)\n")];
    let source = "{{ p @lines:1-1 }}\n\n{{ p @lines:3-3 }}\n";
    assert_eq!(
        denied(&host(vec![numbers()]), source, source, twice),
        vec![(json!("p"), json!([[null, 20, 38]]), "file:x".into()); 2]
    );
}

#[test]
fn a_copy_in_an_included_file_names_the_file_of_its_heading() {
    let files: Files = &[("p", "ü See </#Hi-A>.\n\n"), ("q", "= Hi ![A](file:qq)\n")];
    let host = host(vec![numbers()]);
    let top = "ü\n\n= Hi ![A](file:top)\n\n{{ p }}\n";
    assert_eq!(
        denied(&host, top, top, files),
        vec![(Value::Null, json!([]), "file:top".into()); 2]
    );
    let both = "{{ p }}\n\n{{ q }}\n";
    assert_eq!(
        denied(&host, both, both, files),
        vec![(json!("q"), json!([[null, 9, 16]]), "file:qq".into()); 2]
    );
}

#[test]
fn a_title_of_the_including_document_resolves_there() {
    let source = "[r]: /outer\n\n= Hi ![A][r]\n\n{{ p }}\n";
    let cases: [(Bundle, Files); 3] = [
        (numbers(), &[("p", "See </#Hi-A>.\n\n[r]: /local\n")]),
        (placement(), &[("p", "::: toc\n:::\n\n[r]: /local\n")]),
        (toc(), &[("p", "[r]: /local\n")]),
    ];
    for (bundle, files) in cases {
        let html = rendered(&host(vec![bundle]), source, files);
        assert_eq!(images(&html), ["/outer", "/outer"], "{html}");
    }
}

#[test]
fn two_selections_of_a_file_stay_apart() {
    let files: Files = &[(
        "p",
        "= One ![A][x]\n\n= Two ![A][y]\n\n[x]: /x\n\n[y]: /y\n",
    )];
    let source = "[x]: /no\n\n[y]: /no\n\n{{ p @lines:1-1 }}\n\n{{ p @lines:3-3 }}\n";
    let html = rendered(&host(vec![toc()]), source, files);
    assert_eq!(images(&html), ["/x", "/y", "/x", "/y"], "{html}");
}

#[test]
fn a_denied_definition_is_the_one_of_its_selection() {
    let files: Files = &[(
        "p",
        "= One ![A][x]\n\n[x]: /ok\n\n%% #region b\n= Two ![B][x]\n\n[x]: javascript:second\n%% #endregion b\n",
    )];
    let source = "{{ p @lines:1-3 }}\n\n{{ p @lines:6-8 }}\n";
    let host = host(vec![toc()]);
    assert_eq!(
        images(&rendered(&host, source, files)),
        ["/ok", "", "/ok", ""]
    );
    let found = denied(&host, source, source, files);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0], found[1]);
    assert_eq!(
        (&found[0].0, &*found[0].2),
        (&json!("p"), "javascript:second")
    );
}

#[test]
fn abbreviations_and_footnotes_are_those_of_the_file() {
    let files: Files = &[("p", "= The HTML page\n\n*[HTML]: Inner\n")];
    let source = "HTML\n\n*[HTML]: Outer\n\n{{ p }}\n";
    let html = rendered(&host(vec![toc()]), source, files);
    let titles: Vec<_> = html
        .split("<abbr title=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(titles, ["Inner", "Outer", "Inner"], "{html}");

    let files: Files = &[("p", "= Hi[^n] ![A][r]\n\n[^n]: Inner\n\n[r]: /local\n")];
    let html = rendered(
        &host(vec![toc()]),
        "Top[^n]\n\n[^n]: Outer\n\n{{ p }}\n",
        files,
    );
    let entry = "<a href=\"#Hi-A\">Hi <img src=\"/local\" alt=\"A\"></a>";
    assert!(entries(&html).contains(entry), "{html}");
    assert_eq!(html.matches("<li id=\"fn").count(), 2, "{html}");
}

#[test]
fn a_snippet_in_a_title_resolves_in_the_file_that_defines_it() {
    let files: Files = &[
        (
            "p",
            "{$own}: ![A][r]\n\n{{ q }}\n\n= Hi {{ $own }} *b {{ $deep }}* ![A][r]\n\n[r]: /p\n",
        ),
        ("q", "{$deep}: ![A][r]\n\n[r]: /q\n"),
    ];
    for bundle in [toc(), toc().without_renderers()] {
        let html = rendered(&host(vec![bundle]), "[r]: /outer\n\n{{ p }}\n", files);
        let (listed, heading) = html.split_once("<h1>").unwrap();
        assert_eq!(images(heading), ["/p", "/q", "/p"], "{html}");
        assert_eq!(images(listed), images(heading), "{html}");
    }
}

#[test]
fn an_inline_extension_in_a_title_keeps_its_file() {
    let files: Files = &[("p", "= :x[![A][r]]\n\n[r]: /local\n")];
    for bundle in [toc(), toc().without_renderers()] {
        let html = rendered(&host(vec![bundle]), "[r]: /outer\n\n{{ p }}\n", files);
        assert_eq!(images(&html), ["/local", "/local"], "{html}");
    }
}

#[test]
fn a_copied_snippet_gets_no_second_roundtrip_carrier() {
    let files: Files = &[("p", "{$s}: *b*\n\n= Hi {{ $s }}\n")];
    let mut options = options(files);
    options.roundtrip = true;
    let host = host(vec![toc()]);
    let alone = host.render(files[0].1, &options).unwrap();
    let html = host.render("{{ p }}\n", &options).unwrap();
    assert_eq!(entries(&html), entries(&alone));
}

pub fn parsed(host: &Carve, source: &str, files: Files) -> Tree {
    let mut parse = ParseOptions::default();
    parse.includes = Some(includes(files));
    host.parse(source, &parse).unwrap()
}

pub fn diffed(host: &Carve, old: (&str, Files), next: (&str, Files)) -> String {
    let (old, next) = (parsed(host, old.0, old.1), parsed(host, next.0, next.1));
    host.render_diff(&old, &next, &RenderOptions::default())
        .unwrap()
}

#[test]
fn a_snippet_in_a_title_of_a_claimed_body_resolves_in_the_file_that_defines_it() {
    let heading = "= Hi {{ $s }} ![A][r]\n";
    for (open, close) in [
        ("", ""),
        ("::: details [T]\n", ":::\n"),
        ("::: spoiler [T]\n", ":::\n"),
        ("::: details [T]\n{{ x }}\n\n", ":::\n"),
        ("::: details [T]\n:::: spoiler [T]\n", "::::\n:::\n"),
        ("> - ::: details [T]\n>   ", ">   :::\n"),
    ] {
        let page = format!("{{{{ q }}}}\n\n{open}{heading}{close}\n[r]: /p\n");
        let page: &'static str = Box::leak(page.into_boxed_str());
        let q = ("q", "{$s}: ![A][r]\n\n[r]: /q\n");
        let files: Files = Box::leak(Box::new([("p", page), q, ("x", "x\n\n[r]: /x\n")]));
        for bundles in [
            vec![details(), spoiler(), numbers()],
            vec![numbers(), details(), spoiler()],
        ] {
            let source = "[r]: /outer\n\nSee </#Hi-A-A>.\n\n{{ p }}\n";
            let html = rendered(&host(bundles), source, files);
            assert_eq!(images(&html), ["/q", "/p", "/q", "/p"], "{open}{html}");
        }
    }
}

#[test]
fn a_changed_definition_of_an_included_file_is_marked_in_a_diff() {
    const PLAIN: &str = "= Hi ![A][r]\n\n[r]: /u\n";
    const BIG: &str = "= Hi ![A][r]\n\n{.big}\n[r]: /u\n";
    let files: Files = &[
        ("p", PLAIN),
        ("q", BIG),
        ("deep", "= Hi ![A][r]\n"),
        ("mid", "{{ deep }}\n\n[r]: /u\n"),
        ("big", "{{ deep }}\n\n{.big}\n[r]: /u\n"),
    ];
    for (lead, host) in copies() {
        for (old, next) in [("p", "q"), ("q", "p"), ("mid", "big"), ("big", "mid")] {
            let side = |file: &str| format!("{lead}{{{{ {file} }}}}\n");
            let html = diffed(&host, (&side(old), files), (&side(next), files));
            assert!(html.contains("class=\"big\""), "{html}");
            assert!(!unmarked(&html).contains("class=\"big\""), "{html}");
        }
    }
}

/// The parts of a diff outside of every mark.
fn unmarked(html: &str) -> String {
    let (mut out, mut depth) = (String::new(), 0);
    for part in html.split('<') {
        match part {
            _ if part.starts_with("ins") || part.starts_with("del") => depth += 1,
            _ if part.starts_with("/ins") || part.starts_with("/del") => depth -= 1,
            _ if depth == 0 => out.push_str(part),
            _ => {}
        }
    }
    out
}

#[test]
fn a_snippet_of_an_included_file_keeps_its_file_in_a_diff() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /q\n")];
    for lead in ["= ", "", "- ", "> ", "|= "] {
        for bundles in [vec![], vec![numbers()], vec![toc(), details()]] {
            let host = host(bundles);
            let side = |word: &str| {
                format!(
                    "[r]: /outer\n\n{{{{ q }}}}\n\n{lead}{word} {{{{ $s }}}} *b {{{{ $s }}}}* ![B][r]\n"
                )
            };
            let (old, next) = (side("Hi"), side("Hello"));
            let html = diffed(&host, (&old, files), (&next, files));
            let whole = host.render_tree(&parsed(&host, &next, files), &RenderOptions::default());
            // A list of contents and a numbered heading are marked as a whole, once for each side.
            let expected = images(&whole.unwrap());
            let (expected, found) = (expected.get(..3).unwrap(), images(&html));
            assert!(!found.is_empty(), "{lead}{html}");
            assert!(found.chunks(3).all(|own| own == expected), "{lead}{html}");
        }
    }
}

#[test]
fn every_reference_of_a_snippet_keeps_its_file_in_a_diff() {
    let files: Files = &[(
        "q",
        "{$s}: HTML[^n] [l][r] [![A][r]](u)\n\n*[HTML]: Inner\n\n[^n]: Note\n\n[r]: /q\n",
    )];
    let outer = "*[HTML]: Outer\n\n[r]: /outer\n\n{{ q }}\n\n";
    for host in [host(vec![]), host(vec![numbers()])] {
        let side = |word: &str| format!("{outer}= {word} {{{{ $s }}}}\n");
        let html = diffed(&host, (&side("Hi"), files), (&side("Hello"), files));
        for part in [
            "<abbr title=\"Inner\">",
            "<a href=\"/q\">l</a>",
            "<img src=\"/q\"",
            "<sup>1</sup>",
        ] {
            assert!(html.contains(part), "{part} {html}");
        }
        assert!(!html.contains("uter"), "{html}");
    }
}

/// An include in a claimed body stands in its slot and in its fallback, and still counts once.
#[test]
fn an_include_in_a_claimed_body_moves_no_other_file() {
    let files: Files = &[
        ("x", "x\n\n[r]: /x\n"),
        ("q", "{$s}: ![A][r]\n\n[r]: /q\n"),
        ("z", "z\n\n[r]: /z\n"),
    ];
    let body = "::: details [T]\n{{ x }}\n:::\n\n{{ q }}\n\n{{ z }}\n";
    for bundles in [vec![details()], vec![details(), numbers()]] {
        let host = host(bundles);
        let side = |word: &str| {
            format!("[r]: /outer\n\nSee </#h>.\n\n{body}\n{{#h}}\n= {word} {{{{ $s }}}}\n")
        };
        let html = rendered(&host, &side("Hi"), files);
        assert!(images(&html).iter().all(|src| src == "/q"), "{html}");
        let html = diffed(&host, (&side("Hi"), files), (&side("Hello"), files));
        assert!(images(&html).iter().all(|src| src == "/q"), "{html}");
    }
}

/// A claim leaves each include of its body in the fallback as well.
#[test]
fn a_snippet_beside_or_in_a_claimed_body_resolves_in_the_file_that_defines_it() {
    let files: Files = &[
        ("x", "x\n\n{.x}\n[r]: /x\n"),
        ("q", "{$s}: ![A][r]\n\n{{ $s }}\n\n{.q}\n[r]: /q\n"),
    ];
    for source in [
        "{{ q }}\n\n::: details [T]\n{{ x }}\n:::\n\n{{ x }}\n\n{{ $s }}\n",
        "::: details [T]\n{{ x }}\n:::\n\n{{ q }}\n\n{{ $s }}\n",
        "::: details [T]\n{{ x }}\n\n{{ q }}\n:::\n\n{{ $s }}\n",
        "::: details [T]\n::: spoiler [T]\n{{ x }}\n\n{{ q }}\n:::\n:::\n\n{{ $s }}\n",
    ] {
        let source = format!("[r]: /outer\n\n{source}");
        for bundles in [
            vec![details(), spoiler()],
            vec![numbers(), details(), spoiler()],
            vec![details().without_renderers(), spoiler()],
        ] {
            let host = host(bundles);
            let html = rendered(&host, &source, files);
            assert_eq!(images(&html), ["/q", "/q"], "{source}{html}");
            assert_eq!(html.matches("class=\"q\"").count(), 2, "{source}{html}");
            let tree = without_positions(&parsed(&host, &source, files));
            let html = host.render_tree(&tree, &RenderOptions::default()).unwrap();
            assert_eq!(images(&html), ["/q", "/q"], "{source}{html}");
        }
    }
}

pub fn without_positions(tree: &Tree) -> Tree {
    fn strip(value: &mut Value) {
        match value {
            Value::Array(items) => items.iter_mut().for_each(strip),
            Value::Object(fields) => {
                fields.remove("pos");
                fields.values_mut().for_each(strip);
            }
            _ => {}
        }
    }
    let mut value: Value = serde_json::from_str(&encode_tree(tree)).unwrap();
    strip(&mut value);
    decode_tree(&value.to_string(), &TreeReadOptions::default()).unwrap()
}

#[test]
fn a_snippet_from_another_file_is_marked_where_nothing_else_changes() {
    let files: Files = &[
        ("a", "{$s}: ![A][r]\n\n[r]: /a\n"),
        ("b", "{$t}: ![A][r]\n\n[r]: /b\n"),
    ];
    for bundles in [vec![], vec![details()]] {
        let side = |name: &str| format!("{{{{ a }}}}\n\n{{{{ b }}}}\n\nHi {{{{ ${name} }}}}\n");
        let html = diffed(&host(bundles), (&side("s"), files), (&side("t"), files));
        assert_eq!(images(&html), ["/a", "/b"], "{html}");
        assert!(
            !unmarked(&html).contains("<img") && !unmarked(&html).contains("src="),
            "{html}"
        );
    }
}

#[test]
fn equal_snippets_in_a_heading_without_positions_keep_their_file() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /q\n")];
    let host = host(vec![numbers()]);
    let source = "[r]: /top\n\n{{ q }}\n\n= Hi {{ $s }} and {{ $s }} and {{ $s }}\n";
    let tree = without_positions(&parsed(&host, source, files));
    let html = host.render_tree(&tree, &RenderOptions::default()).unwrap();
    assert_eq!(images(&html), ["/q", "/q", "/q"], "{html}");
}

#[test]
fn a_node_equal_to_a_snippet_copy_keeps_its_own_file_without_positions() {
    let host = host(vec![numbers()]);
    let check = |source: &str, files: Files, expected: &[&str]| {
        let tree = without_positions(&parsed(&host, source, files));
        let html = host.render_tree(&tree, &RenderOptions::default()).unwrap();
        assert_eq!(images(&html), expected, "{source}{html}");
    };
    let files: Files = &[("q", "{$s}: ![A][r]\n\n![A][r]\n\n[r]: /q\n")];
    check(
        "{{ q }}\n\n= Ho {{ $s }}\n\n[r]: /top\n",
        files,
        &["/q", "/q"],
    );
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /q\n")];
    let source = "{{ q }}\n\n= ![A][r] x {{ $s }} y ![A][r]\n\n[r]: /top\n";
    check(source, files, &["/top", "/q", "/top"]);
}

#[test]
fn an_include_in_nested_claims_without_positions_is_one_include() {
    let host = host(vec![
        details(),
        ext::spoiler(ext::SpoilerOptions::default()),
    ]);
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /q\n")];
    for inner in ["{{ q @code:js }}", "{{ q @lines:9 }}"] {
        let source = format!(
            "::: details\n::: spoiler\n{inner}\n:::\n\n{{{{ q }}}}\n:::\n\nZ {{{{ $s }}}}\n\n[r]: /outer\n"
        );
        let tree = without_positions(&parsed(&host, &source, files));
        let html = host.render_tree(&tree, &RenderOptions::default()).unwrap();
        assert_eq!(images(&html), ["/q"], "{source}{html}");
    }
}
