//! carve#8753: the index budget looks up the heading that a reference falls back to in the file of the index, and counts
//! raw content that the profile writes as text.
use carve::api::extensions::{self, IndexOptions};
use carve::api::{self, Carve, DocumentTransform, IncludeAnswer, Profile, RenderOptions, Tree};
use carve::api::{Extension, ExtensionDeclaration};
use carve::include::{Cause, Includes, Request};
use serde_json::Value;
use std::sync::Arc;

const INDEXES: usize = 60;
const CHILD: &str = ":index[[a][Some]]\n\n[Some]: /path\n";

fn filled(text: &str) -> String {
    text.replace('@', &"a".repeat(30_000))
        .replace("INDEXES", &"::: index\n:::\n\n".repeat(INDEXES))
}

fn render(source: &str, child: &str, opts: RenderOptions) -> (usize, usize) {
    render_with(Carve::new(), source, child, opts)
}

fn render_with(
    mut host: Carve,
    source: &str,
    child: &str,
    mut opts: RenderOptions,
) -> (usize, usize) {
    let child = filled(child);
    opts.includes = Some(Includes::new(Arc::new(move |request: &Request<'_>| {
        if request.path == "c" {
            Ok(IncludeAnswer::new(
                child.clone().into_bytes(),
                "c".to_string(),
            ))
        } else {
            Err(Cause::NotFound)
        }
    })));
    host.register(extensions::index(IndexOptions::default()))
        .unwrap();
    let html = host.render(&filled(source), &opts).unwrap();
    (html.len(), html.matches("href=\"#idx-").count())
}

fn assert_bounded((bytes, links): (usize, usize), what: &str) {
    assert!(
        (900_000..1_150_000).contains(&bytes) && links < INDEXES,
        "{what}: {bytes} bytes, {links} links"
    );
}

fn note(key: &str, id: &str) -> String {
    format!("[^{key}]: note\n\n  {{id=\"{id}\"}}\n  = Some\n\n")
}

#[test]
fn the_heading_that_a_copied_reference_falls_back_to_counts() {
    let top = "{#@}\n= Some\n\n{{ c }}\n\nINDEXES";
    let used_first = format!(
        "x[^b] y[^a]\n\n{}{}{{{{ c }}}}\n\nINDEXES",
        note("a", "short"),
        note("b", "@")
    );
    let markup = ":index[[a][So *me*]]\n\n[So *me*]: /path\n";
    for (source, child) in [
        (top, CHILD),
        (top, ":index[[Some][]]\n\n[Some]: /path\n"),
        ("{#@}\n= So *me*\n\n{{ c }}\n\nINDEXES", markup),
        ("{{ c }}\n\nINDEXES{#@}\n= Some\n", CHILD),
        (&used_first, CHILD),
    ] {
        assert_bounded(render(source, child, RenderOptions::default()), source);
    }
}

#[test]
fn a_heading_in_a_used_note_counts() {
    let used = format!("{}{{{{ c }}}}\n\nINDEXES", note("n", "@"));
    let costliest = format!(
        "x[^b] y[^a]\n\n{}{}{{{{ c }}}}\n\nINDEXES",
        note("a", &"a".repeat(7000)),
        note("b", &"&".repeat(6001))
    );
    let own = format!("{}:index[[a][Some][^n]]\n\nINDEXES", note("n", "@"));
    let defined = format!("{{$s}}: :index[[a][Some][^n]]\n\n{}INDEXES", note("n", "@"));
    let unused_key = "[^n]: note\n\n  {#short}\n  = @\n\n:index[[a][@]]\n\nINDEXES";
    for (source, child) in [
        (&format!("x[^n]\n\n{used}"), CHILD),
        (&format!("= x[^n]\n\n{used}"), CHILD),
        (&format!("x[^m]\n\n[^m]: y[^n]\n\n{used}"), CHILD),
        (&costliest, CHILD),
        (&own, ""),
        (&defined, ""),
        (&unused_key.to_string(), ""),
    ] {
        assert_bounded(render(source, child, RenderOptions::default()), source);
    }
}

#[test]
fn a_heading_in_an_unused_note_does_not_count() {
    let unused = format!("{}:index[[a][Some]]\n\nINDEXES", note("n", "@"));
    let later =
        "x[^n]\n\n[^n]: note\n\n  = Some\n\n  {#@}\n  = Some\n\n:index[[a][Some]]\n\nINDEXES";
    for source in [
        &unused,
        &format!("[^m]: y[^n]\n\n{unused}"),
        &format!("{{$s}}: x[^n]\n\n{unused}"),
        later,
    ] {
        let (bytes, links) = render(source, "", RenderOptions::default());
        assert_eq!(links, INDEXES, "{source}: {bytes} bytes");
    }
}

#[test]
fn a_reference_without_a_heading_counts_as_its_source() {
    let top = "{#@}\n= Some\n\n{{ c }}\n\nINDEXES";
    let body_wins = format!(
        "x[^n]\n\n{}{{{{ c }}}}\n\n= Some\n\nINDEXES",
        note("n", "@")
    );
    for (source, child) in [
        ("{{ c }}\n\nINDEXES", ":index[[a][r]]\n\n[r]: #@\n"),
        (top, ":index[![a][Some]]\n\n[Some]: /path\n"),
        (top, ":index[[Some]]\n\n[Some]: /path\n"),
        ("= Some\n\n{#@}\n= Some\n\n{{ c }}\n\nINDEXES", CHILD),
        (&body_wins, CHILD),
    ] {
        let (bytes, links) = render(source, child, RenderOptions::default());
        assert_eq!(links, INDEXES, "{source} {child}: {bytes} bytes");
    }
}

#[test]
fn raw_content_that_the_profile_writes_as_text_counts() {
    for (term, raw_html) in [("a`@`{=latex}", false), ("a`@`{=html}", true)] {
        let mut opts = RenderOptions::default();
        opts.profile = Profile::Article;
        opts.raw_html = raw_html;
        let source = format!(":index[{term}]\n\nINDEXES");
        assert_bounded(render(&source, "", opts), term);
    }
}

#[test]
fn a_note_counts_in_the_file_of_its_mark() {
    let long = note("n", "@");
    let own = "x[^n]\n\n[^n]: own\n\n";
    let entry = ":index[[a][Some]]\n";
    for (source, child) in [
        (
            format!("{own}{{{{ c }}}}\n\nINDEXES"),
            format!("{long}{entry}"),
        ),
        (
            format!("{{{{ c }}}}\n\n{long}INDEXES"),
            format!("{own}{entry}"),
        ),
        (format!("{own}{long}{entry}\nINDEXES"), String::new()),
    ] {
        let (bytes, links) = render(&source, &child, RenderOptions::default());
        assert_eq!(links, INDEXES, "{source} {child}: {bytes} bytes");
    }
    for (source, child) in [
        (
            format!("{long}{{{{ c }}}}\n\nINDEXES"),
            ":index[[a][Some][^n]]\n\n[^n]: own\n".to_string(),
        ),
        (
            "{{ c }}\n\nINDEXES".to_string(),
            format!("x[^n]\n\n{long}{entry}"),
        ),
    ] {
        let rendered = render(&source, &child, RenderOptions::default());
        assert_bounded(rendered, &source);
    }
}

/// Renders `held`, an extension that no renderer writes, behind an entry for the heading it holds.
fn beside_an_extension(held: &str) -> (usize, usize) {
    let mut host = Carve::new();
    host.register(extensions::index(IndexOptions::default()))
        .unwrap();
    let source = filled(":index[[a][Some]]\n\nINDEXES");
    let mut tree: Value = serde_json::from_str(&api::encode_tree(
        &host.parse(&source, &api::ParseOptions::default()).unwrap(),
    ))
    .unwrap();
    let extension: Value = serde_json::from_str(&filled(held)).unwrap();
    tree["children"].as_array_mut().unwrap().push(extension);
    let declaration =
        serde_json::json!({"name":"ex.held", "version":"1", "required":false, "slots":[]});
    tree["extensions"].as_array_mut().unwrap().push(declaration);
    let read = api::TreeReadOptions::default();
    let tree = api::decode_tree(&tree.to_string(), &read).unwrap();
    let html = host.render_tree(&tree, &RenderOptions::default()).unwrap();
    (html.len(), html.matches("href=\"#idx-").count())
}

#[test]
fn a_heading_in_the_fallback_of_an_extension_counts() {
    let heading = r#"{"type":"heading","level":1,"attrs":{"id":"ID"},"children":[{"type":"text","value":"Some"}]}"#;
    let held = format!(
        r#"{{"type":"block_extension","name":"ex.held","version":"1","children":[{}],"fallback":[{}]}}"#,
        heading.replace("ID", "short"),
        heading.replace("ID", "@")
    );
    assert_bounded(beside_an_extension(&held), "fallback");
}

/// C2-H-172: the `roundtrip` carrier of raw HTML is escaped text.
#[test]
fn escaped_raw_content_drops_its_bidirectional_controls() {
    let mut opts = RenderOptions::default();
    opts.roundtrip = true;
    let html = Carve::new().render("a`x\u{202e}y`{=html}", &opts).unwrap();
    assert_eq!(html, "<p>a<span data-carve-raw=\"html\">xy</span></p>");
}

/// Edits the blocks of every file before the index transform runs.
struct Edit(EditBlocks);

type EditBlocks = fn(Vec<Value>) -> Vec<Value>;

impl Edit {
    fn files(&self, children: &mut Value) {
        let blocks = (self.0)(std::mem::take(children.as_array_mut().unwrap()));
        *children = blocks.into();
        for node in children.as_array_mut().unwrap() {
            if node["type"] == "include" && node["children"].is_array() {
                self.files(&mut node["children"]);
            }
        }
    }
}

impl DocumentTransform for Edit {
    fn transform(&self, view: Tree) -> Result<Tree, api::Error> {
        let mut value: Value = serde_json::from_str(&api::encode_tree(&view)).unwrap();
        self.files(&mut value["children"]);
        api::decode_tree(&value.to_string(), &api::TreeReadOptions::default())
    }
}

fn without(children: Vec<Value>, kind: &str) -> Vec<Value> {
    children.into_iter().filter(|n| n["type"] != kind).collect()
}

/// C2-N-092: a copy names the note of the file that defined the snippet, also where the definition is gone.
#[test]
fn a_note_that_a_snippet_copy_names_counts_after_a_transform() {
    let edits: [(&str, EditBlocks); 4] = [
        ("removed", |all| without(all, "snippet_definition")),
        ("moved", |mut all| {
            all.sort_by_key(|n| n["type"] == "snippet_definition");
            all
        }),
        ("copied", |all| {
            let twice = |n: Value| {
                if n["type"] == "include" {
                    vec![n.clone(), n]
                } else {
                    vec![n]
                }
            };
            all.into_iter().flat_map(twice).collect()
        }),
        ("placed", |mut all| {
            let marks = all.iter_mut().filter_map(|n| n["children"].as_array_mut());
            for mark in marks.flatten().filter(|n| n["type"] == "footnote_ref") {
                mark["pos"] = serde_json::json!({
                    "startLine": 1, "endLine": 1, "startColumn": 1, "endColumn": 2, "startOffset": 0, "endOffset": 1,
                });
            }
            all
        }),
    ];
    let long = note("n", "@");
    let entry = ":index[[a][Some]]\n\nINDEXES";
    for (name, edit) in edits {
        for (source, child) in [
            (
                format!("{{{{ c }}}}\n\n{{{{ $s }}}}\n\n[^n]: own\n\n{entry}"),
                format!("{{$s}}: x[^n]\n\n{long}"),
            ),
            (
                format!("{{$s}}: x[^n]\n\n{{{{ c }}}}\n\n{long}{entry}"),
                "{{ $s }}\n\n[^n]: own\n".to_string(),
            ),
        ] {
            let mut host = Carve::new();
            let declaration = ExtensionDeclaration::new("ex.edit", "1");
            host.register_extension(Extension::new(declaration).with_transform(Edit(edit)))
                .unwrap();
            let rendered = render_with(host, &source, &child, RenderOptions::default());
            assert_bounded(rendered, &format!("{name}: {source}"));
        }
    }
}

#[test]
fn a_mark_that_no_snippet_copy_writes_names_only_the_note_of_its_file() {
    let entry = ":index[[a][Some]]\n\nINDEXES";
    let long = note("n", "@");
    let unplaced: EditBlocks = |mut all| {
        let marks = all.iter_mut().filter_map(|n| n["children"].as_array_mut());
        for mark in marks.flatten().filter(|n| n["type"] == "footnote_ref") {
            mark.as_object_mut().unwrap().remove("pos");
        }
        all
    };
    for (source, child, uses) in [
        (
            format!("{{$s}}: :other[x[^n]]\n\n{long}{entry}"),
            String::new(),
            1,
        ),
        (
            format!(":index[[a][Some]]\n\n{{$s}}: :index[[a][Some][^n]]\n\n{long}INDEXES"),
            String::new(),
            2,
        ),
        (
            format!("x[^n]\n\n[^n]: own\n\n{{{{ c }}}}\n\n{entry}"),
            long.clone(),
            1,
        ),
    ] {
        let mut host = Carve::new();
        let declaration = ExtensionDeclaration::new("ex.edit", "1");
        host.register_extension(Extension::new(declaration).with_transform(Edit(unplaced)))
            .unwrap();
        let (_, links) = render_with(host, &source, &child, RenderOptions::default());
        assert_eq!(links, uses * INDEXES, "{source}");
    }
}
