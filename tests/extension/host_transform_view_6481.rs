//! C2-A-029, C2-X-054: the view a host transform receives declares what the transforms before it added.
use carve::RenderOptions;
use carve::api::extensions::{
    Bundle, HeadingNumbersOptions, HeadingPermalinksOptions, HeadingReferenceOptions, Position,
    TableOfContentsOptions, heading_numbers, heading_permalinks, heading_reference,
    table_of_contents,
};
use carve::api::{
    self, Carve, DocumentTransform, Error, Extension, ExtensionDeclaration, StandardExtension,
    Tree, TreeReadOptions,
};
use carve::options::Profile;
use std::sync::{Arc, Mutex};

const STANDARD: [&str; 14] = [
    "carve.autolink",
    "carve.codeCallouts",
    "carve.externalLinks",
    "carve.glossary",
    "carve.headingNumbers",
    "carve.headingPermalinks",
    "carve.headingReference",
    "carve.index",
    "carve.semanticSpan",
    "carve.smartQuotes",
    "carve.tabNormalize",
    "carve.tableChart",
    "carve.toc",
    "carve.tocPlacement",
];

const DOCUMENT: &str = "= A :index[b] :x[y] \"q\"^[n]\n\nSee [A][], </#B> and https://example.com.\n\n\
== B\n\n``` js\nx // <1>\n```\n1. one\n\n::: toc\n:::\n\n::: glossary\n: t\n  d\n:::\n\n::: index\n:::\n\n\
{chart=bar}\n|= x |= y |\n| 1 | 2 |\n\n> = C\n";

/// Returns its view through the tree reader, as a binding does.
struct Reread(Arc<Mutex<Vec<ExtensionDeclaration>>>);

impl DocumentTransform for Reread {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let tree = api::decode_tree(&api::encode_tree(&view), &TreeReadOptions::default())?;
        *self.0.lock().unwrap() = tree.document().extensions.clone().unwrap_or_default();
        Ok(tree)
    }
}

/// `host` with the host transform, which stores the declarations it saw in `seen`.
fn with_reread(host: &Carve, seen: &Arc<Mutex<Vec<ExtensionDeclaration>>>) -> Carve {
    let mut with = host.clone();
    let declaration = ExtensionDeclaration::new("host.transform", "1");
    let transform = Reread(Arc::clone(seen));
    with.register_extension(Extension::new(declaration).with_transform(transform))
        .unwrap();
    with
}

/// The render with a host transform after the transforms of `host`, and the declarations it saw.
fn reread_with(
    host: &Carve,
    source: &str,
    opts: &RenderOptions,
) -> (String, Vec<ExtensionDeclaration>) {
    let seen = Arc::default();
    let plain = host.render_with_diagnostics(source, opts).unwrap();
    let out = with_reread(host, &seen)
        .render_with_diagnostics(source, opts)
        .unwrap();
    assert_eq!(out.html, plain.html);
    assert_eq!(out.diagnostics, plain.diagnostics);
    let seen = seen.lock().unwrap().clone();
    (out.html, seen)
}

fn reread(host: &Carve, source: &str) -> (String, Vec<ExtensionDeclaration>) {
    reread_with(host, source, &RenderOptions::default())
}

fn host(bundles: impl IntoIterator<Item = Bundle>) -> Carve {
    let mut host = Carve::new();
    for bundle in bundles {
        host.register(bundle).unwrap();
    }
    host
}

fn declared(name: &str, slots: &[&str]) -> ExtensionDeclaration {
    let mut declaration = ExtensionDeclaration::new(name, "1");
    declaration.slots = slots.iter().map(ToString::to_string).collect();
    declaration
}

fn permalinks() -> Bundle {
    heading_permalinks(HeadingPermalinksOptions::default())
}

fn numbers() -> Bundle {
    heading_numbers(HeadingNumbersOptions::default())
}

fn toc() -> Bundle {
    table_of_contents(TableOfContentsOptions::default())
}

#[test]
fn heading_numbers_are_declared() {
    let (html, seen) = reread(&host([numbers()]), "= A\n");
    assert_eq!(
        html,
        "<section id=\"A\">\n  <h1><span class=\"section-number\">1</span> A</h1>\n</section>"
    );
    assert_eq!(seen, [declared("carve.headingNumbers", &[])]);
}

#[test]
fn heading_permalinks_are_declared() {
    let (html, seen) = reread(&host([permalinks()]), "= A\n");
    assert!(html.contains("class=\"permalink\""), "{html}");
    assert_eq!(seen, [declared("carve.headingPermalinks", &[])]);
}

#[test]
fn a_table_of_contents_is_declared() {
    let (html, seen) = reread(&host([toc()]), "= A\n");
    assert!(html.starts_with("<nav class=\"toc\""), "{html}");
    assert_eq!(seen, [declared("carve.toc", &["list"])]);
    // Without an entry the transform inserts no node.
    assert_eq!(reread(&host([toc()]), "a\n").1, []);
}

#[test]
fn the_three_together_are_each_declared_once() {
    let (_, seen) = reread(&host([toc(), permalinks(), numbers()]), DOCUMENT);
    assert_eq!(
        seen,
        [
            declared("carve.headingNumbers", &[]),
            declared("carve.headingPermalinks", &[]),
            declared("carve.toc", &["list"]),
        ]
    );
}

#[test]
fn the_options_keep_the_view_readable() {
    let mut links = HeadingPermalinksOptions::default();
    links.prepend = true;
    links.show_on_hover = true;
    links.copy_to_clipboard = true;
    links.lowercase_ids = true;
    let mut contents = TableOfContentsOptions::default();
    contents.collapsible = true;
    contents.position = Position::Bottom;
    reread(
        &host([heading_permalinks(links), table_of_contents(contents)]),
        DOCUMENT,
    );
}

/// C2-X-022: the list copies titles, whose claimed nodes must not stand in the fallback.
#[test]
fn a_title_with_an_extension_node_keeps_a_core_fallback() {
    let mut carve = Carve::new();
    for name in ["carve.index", "carve.toc"] {
        enable(&mut carve, name);
    }
    reread(&carve, "= A :index[b]\n\n::: index\n:::\n");
}

/// C2-H-083, C2-H-177: a later transform and a profile still know the references the headings resolved.
#[test]
fn frozen_heading_references_survive_the_reader() {
    for frozen in [numbers, permalinks] {
        let carve = host([frozen()]);
        let source = "= A\n\n== B\n\n[A][], [x][A], [A] and </#B>.\n";
        let references = || heading_reference(HeadingReferenceOptions::default());
        let mut before = carve.clone();
        before.register(references()).unwrap();
        let mut after = with_reread(&carve, &Arc::default());
        after.register(references()).unwrap();
        let opts = RenderOptions::default();
        let html = before.render(source, &opts).unwrap();
        assert!(html.contains("heading-ref"), "{html}");
        assert_eq!(after.render(source, &opts).unwrap(), html);

        let mut opts = RenderOptions::default();
        opts.profile = Profile::Comment;
        let (html, _) = reread_with(&carve, source, &opts);
        assert!(html.contains("&lt;/#B&gt;"), "{html}");
    }
}

/// `source` as a tree that declares `name` at `version`, after `edit`.
fn declaring(
    source: &str,
    (name, version): (&str, &str),
    edit: impl FnOnce(&mut serde_json::Value),
) -> Tree {
    let parsed = api::parse(source, &api::ParseOptions::default()).unwrap();
    let mut wire: serde_json::Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    wire["extensions"] = serde_json::json!([ExtensionDeclaration::new(name, version)]);
    edit(&mut wire);
    api::decode_tree(&wire.to_string(), &TreeReadOptions::default()).unwrap()
}

/// The render of a direct link to a heading that the `comment` profile leaves out, with `value` in its `data`.
fn marked_link(name: &str, value: &str) -> String {
    let tree = declaring("= B\n\n[pay](#B)\n", (name, "1"), |wire| {
        wire["children"][1]["children"][0]["data"] = serde_json::json!({name: value});
    });
    let mut opts = RenderOptions::default();
    opts.profile = Profile::Comment;
    Carve::new().render_tree(&tree, &opts).unwrap()
}

const OWNERS: [&str; 2] = ["carve.headingNumbers", "carve.headingPermalinks"];

/// Only the data of the two heading transforms marks a link; that of a host keeps the link.
#[test]
fn the_data_of_a_host_freezes_no_link() {
    for mark in ["heading-xref\u{1f}Z", "heading-reference\u{1f}fZ"] {
        let html = marked_link("ex.note", mark);
        assert!(html.contains(">pay</a>"), "{html}");
    }
}

/// A form that no transform writes is no mark.
#[test]
fn a_malformed_mark_freezes_no_link() {
    for owner in OWNERS {
        let html = marked_link(owner, "heading-reference\u{1f}fFoo");
        assert!(html.contains("[pay][Foo]"), "{html}");
        for form in ["q", "F", "\u{1f}"] {
            let html = marked_link(owner, &format!("heading-reference\u{1f}{form}Foo"));
            assert!(html.contains(">pay</a>"), "{html}");
        }
    }
}

/// A transform reads its own marks, whatever version of its extension the tree declared before.
#[test]
fn a_declared_version_does_not_hide_the_marks_of_a_transform() {
    for (owner, frozen) in OWNERS.into_iter().zip([numbers, permalinks]) {
        let source = "= B\n\n[B][], [x][B], [B] and </#B>.\n";
        let carve = host([
            frozen(),
            heading_reference(HeadingReferenceOptions::default()),
        ]);
        for profile in [Profile::Full, Profile::Comment] {
            let mut opts = RenderOptions::default();
            opts.profile = profile;
            let [first, second] = ["1", "2"].map(|version| {
                let tree = declaring(source, (owner, version), |_| ());
                carve.render_tree_with_diagnostics(&tree, &opts).unwrap()
            });
            assert_eq!(second.html, first.html);
            assert_eq!(second.diagnostics, first.diagnostics);
            let known: &[&str] = match profile {
                Profile::Comment => &["[B][]", "[x][B]", "&lt;/#B&gt;"],
                _ => &["class=\"heading-ref\""],
            };
            for known in known {
                assert!(second.html.contains(known), "{}", second.html);
            }
        }
    }
}

/// C2-X-022: a title with an extension node, frozen into the fallback of a table before or after it.
#[test]
fn a_frozen_title_keeps_the_fallback_of_a_table_core() {
    let source = "= See </#B> and [B][]\n\n{#B}\n== Other :x[hi]\n\n::: toc\n:::\n";
    for name in ["carve.headingNumbers", "carve.headingPermalinks"] {
        for table in ["carve.toc", "carve.tocPlacement"] {
            for order in [[table, name], [name, table]] {
                let mut carve = Carve::new();
                for name in order {
                    enable(&mut carve, name);
                }
                let (html, _) = reread(&carve, source);
                assert!(html.contains("ext-x"), "{order:?}: {html}");
            }
        }
    }
}

/// The fallback of a claimed extension holds the cross-reference that its source has.
#[test]
fn a_frozen_title_keeps_the_fallback_of_a_claimed_extension_core() {
    let source = "a :index[</#B>] b\n\n{#B}\n== Other :x[hi]\n\n::: glossary\n: </#B>\n  </#B>\n:::\n\n::: index\n:::\n";
    for frozen in ["carve.headingNumbers", "carve.headingPermalinks"] {
        let claiming = ["carve.index", "carve.glossary"];
        for order in [
            [claiming[0], claiming[1], frozen],
            [frozen, claiming[0], claiming[1]],
        ] {
            let mut carve = Carve::new();
            for name in order {
                enable(&mut carve, name);
            }
            reread(&carve, source);
        }
    }
}

/// The copy goes into every fallback of the view, those in metadata too, and its title may hold an extension in metadata.
#[test]
fn a_frozen_title_is_core_in_the_fallbacks_of_metadata() {
    let extension = |name: &str, field: &str, node: serde_json::Value| serde_json::json!({"type": "inline_extension", "name": name, "children": [], field: [node]});
    let text = serde_json::json!({"type": "text", "value": "hi"});
    for frozen in ["carve.headingNumbers", "carve.headingPermalinks"] {
        let tree = declaring(
            "a </#B>\n\n{#B}\n== Other [x]{.c}\n",
            ("ex.note", "1"),
            |wire| {
                let mut plain = extension("x", "children", text.clone());
                plain.as_object_mut().unwrap().remove("fallback");
                let title = wire["children"][1]["children"].as_array_mut().unwrap();
                title.last_mut().unwrap()["metadata"] = serde_json::json!({"title": [plain]});
                let xref = wire["children"][0]["children"][1].clone();
                let mut note = extension("ex.note", "fallback", xref);
                note["version"] = "1".into();
                wire["metadata"] = serde_json::json!({"title": [note.clone()]});
                wire["children"][0]["children"][1] = note;
            },
        );
        let mut carve = Carve::new();
        enable(&mut carve, frozen);
        let out = with_reread(&carve, &Arc::default())
            .render_tree_with_diagnostics(&tree, &RenderOptions::default())
            .unwrap();
        let failed = |e: &&api::Entry| e.message.contains("host.transform");
        assert_eq!(out.diagnostics.iter().find(failed), None, "{frozen}");
    }
}

/// C2-X-020: a tree may declare the extension of a table without all slots that the transform fills.
#[test]
fn an_inserted_table_adds_its_slots_to_the_declaration() {
    for (name, before, after) in [
        ("carve.toc", &["own"][..], &["list", "own"][..]),
        ("carve.tocPlacement", &["list"], &["title", "body", "list"]),
    ] {
        let tree = declaring("= A\n\n::: toc\n:::\n", (name, "1"), |wire| {
            wire["extensions"] = serde_json::json!([declared(name, before)]);
        });
        let mut carve = Carve::new();
        enable(&mut carve, name);
        let seen = Arc::default();
        let out = with_reread(&carve, &seen)
            .render_tree_with_diagnostics(&tree, &RenderOptions::default())
            .unwrap();
        assert_eq!(out.diagnostics, []);
        assert_eq!(*seen.lock().unwrap(), [declared(name, after)]);
    }
}

/// C2-H-083: a reference that still has its key is not frozen, so a mark in its `data` is stale.
#[test]
fn a_mark_on_a_link_with_a_key_changes_nothing() {
    let source = "= B\n\n[pay][d]\n\n[d]: #B\n";
    for owner in OWNERS {
        for mark in ["heading-xref\u{1f}Z", "heading-reference\u{1f}fZ"] {
            let [marked, plain] = [Some(mark), None].map(|mark| {
                declaring(source, (owner, "1"), |wire| {
                    if let Some(mark) = mark {
                        wire["children"][1]["children"][0]["data"] =
                            serde_json::json!({owner: mark});
                    }
                })
            });
            let references = heading_reference(HeadingReferenceOptions::default());
            for carve in [Carve::new(), host([references])] {
                for profile in [Profile::Full, Profile::Comment] {
                    let mut opts = RenderOptions::default();
                    opts.profile = profile;
                    let html = carve.render_tree(&marked, &opts).unwrap();
                    assert!(html.contains(">pay</a>"), "{html}");
                    assert!(!html.contains("heading-ref"), "{html}");
                    assert_eq!(html, carve.render_tree(&plain, &opts).unwrap());
                }
            }
        }
    }
}

#[test]
fn every_standard_transform_hands_out_a_readable_view() {
    for name in STANDARD {
        let mut carve = Carve::new();
        enable(&mut carve, name);
        reread(&carve, DOCUMENT);
    }
    let mut forward = Carve::new();
    let mut backward = Carve::new();
    for (first, last) in STANDARD.into_iter().zip(STANDARD.into_iter().rev()) {
        enable(&mut forward, first);
        enable(&mut backward, last);
    }
    reread(&forward, DOCUMENT);
    reread(&backward, DOCUMENT);
}

fn enable(carve: &mut Carve, name: &str) {
    let name: StandardExtension = name.parse().unwrap();
    carve.enable_standard(name, true).unwrap();
}
