//! C2-N-092: a snippet copy resolves in the file of its definition, whatever a document transform does to the view.

use crate::titles_8925::{
    Files, details, diffed, host, images, numbers, parsed, rendered, toc, without_positions,
};
use carve::api::{
    Carve, DocumentTransform, Error, Extension, ExtensionDeclaration, RenderOptions, Tree,
    TreeReadOptions, decode_tree, encode_tree,
};
use serde_json::{Value, json};

const Q: (&str, &str) = ("q", "{$s}: ![A][r]\n\n[r]: /q\n");

/// Edits the JSON of a view.
struct Edit(fn(&mut Value));

impl DocumentTransform for Edit {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut view: Value = serde_json::from_str(&encode_tree(&view)).unwrap();
        (self.0)(&mut view);
        decode_tree(&view.to_string(), &TreeReadOptions::default())
    }
}

fn edited(mut host: Carve, edit: fn(&mut Value)) -> Carve {
    let declaration = ExtensionDeclaration::new("x.edit", "1");
    host.register_extension(Extension::new(declaration).with_transform(Edit(edit)))
        .unwrap();
    host
}

/// Calls `f` with every object of the JSON.
fn each(value: &mut Value, f: &mut dyn FnMut(&mut serde_json::Map<String, Value>)) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| each(item, f)),
        Value::Object(fields) => {
            f(fields);
            fields.values_mut().for_each(|field| each(field, f));
        }
        _ => {}
    }
}

fn without(view: &mut Value, kind: &str, field: &str) {
    each(view, &mut |fields| {
        if fields.get("type").is_some_and(|ty| ty == kind) {
            fields.remove(field);
        }
    });
}

fn is_include(node: &Value) -> bool {
    node["type"] == "include"
}

/// Removes every include at the top level.
fn drop_includes(view: &mut Value) {
    view["children"]
        .as_array_mut()
        .unwrap()
        .retain(|node| !is_include(node));
}

/// Puts the blocks of every include at the top level in its place.
fn unwrap_includes(view: &mut Value) {
    let blocks = view["children"].as_array_mut().unwrap();
    *blocks = std::mem::take(blocks)
        .into_iter()
        .flat_map(|mut node| {
            if !is_include(&node) {
                return vec![node];
            }
            let body = node["children"].as_array_mut().map(std::mem::take);
            body.unwrap_or_default()
        })
        .collect();
}

fn strip_positions(view: &mut Value) {
    without(view, "include", "pos");
}

fn strip_numbers(view: &mut Value) {
    without(view, "include", "data");
}

fn strip_include(view: &mut Value) {
    strip_positions(view);
    strip_numbers(view);
}

fn strip_data(view: &mut Value) {
    each(view, &mut |fields| {
        if fields.contains_key("type") {
            fields.remove("data");
        }
    });
}

fn strip_data_and_shift(view: &mut Value) {
    strip_data(view);
    let more = json!({"type": "paragraph", "children": [{"type": "text", "value": "more"}]});
    view["children"].as_array_mut().unwrap().insert(0, more);
}

type Change = fn(&mut Value);

const EDITS: &[(&str, Change)] = &[
    ("positions", strip_positions),
    ("numbers", strip_numbers),
    ("include", strip_include),
    ("data", strip_data),
    ("data, shifted", strip_data_and_shift),
    ("drop", drop_includes),
    ("unwrap", unwrap_includes),
];

#[test]
fn a_title_copied_into_a_snippet_resolves_in_the_file_of_its_heading() {
    let files: Files = &[("q", "{$s}: *See </#h>* ![B][r]\n\n[r]: /q\n")];
    for bundles in [
        vec![numbers()],
        vec![toc(), numbers()],
        vec![details(), numbers()],
    ] {
        let host = host(bundles);
        let side = |word: &str| {
            format!(
                "[r]: /outer\n\n{{{{ q }}}}\n\n{{#h}}\n= T ![A][r]\n\nHi {{{{ $s }}}}\n\n{word}\n"
            )
        };
        let whole = host.render_tree(&parsed(&host, &side("b"), files), &RenderOptions::default());
        let whole = images(&whole.unwrap());
        assert!(
            whole.ends_with(&["/outer".into(), "/outer".into(), "/q".into()]),
            "{whole:?}"
        );
        let html = diffed(&host, (&side("a"), files), (&side("b"), files));
        assert_eq!(images(&html), whole, "{html}");
    }
}

#[test]
fn equal_snippets_of_two_files_keep_their_files_when_the_headings_move() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n{.a}\n[r]: /u\n"),
        ("b", "{$b}: ![A][r]\n\n{.b}\n[r]: /u\n"),
    ];
    let source = "{{ a }}\n\n{{ b }}\n\n= X {{ $a }}\n\n= X {{ $b }}\n\n= X {{ $a }}\n";
    for bundles in [
        vec![numbers()],
        vec![toc()],
        vec![toc(), numbers()],
        vec![numbers(), toc()],
    ] {
        let host = host(bundles);
        for bare in [false, true] {
            let mut tree = parsed(&host, source, files);
            if bare {
                tree = without_positions(&tree);
            }
            let html = host.render_tree(&tree, &RenderOptions::default()).unwrap();
            let classes: Vec<_> = html
                .split("<img")
                .skip(1)
                .map(|image| &image[image.find("class=\"").unwrap() + 7..][..1])
                .collect();
            assert!(
                classes.chunks(3).all(|own| own == ["a", "b", "a"]),
                "{html}"
            );
        }
    }
}

#[test]
fn a_copy_keeps_its_file_when_a_transform_changes_the_include() {
    let nested: Files = &[
        ("p", "{{ q }}\n\n[t]: /p\n"),
        ("q", "{$s}: ![A][r] ![B][t] ![C][o]\n\n[r]: /q\n"),
    ];
    let source = "[r]: /outer\n[t]: /outer\n[o]: /outer\n\n= Hi {{ $s }}\n\nText {{ $s }} ![D][r]\n\n{{ FILE }}\n";
    for (name, edit) in EDITS {
        for bundles in [vec![], vec![numbers()], vec![numbers(), details()]] {
            let host = edited(host(bundles), *edit);
            let html = rendered(&host, &source.replace("FILE", "p"), nested);
            // An unwrapped `p` leaves the include of `q` in the document, so its file looks outward there.
            let copy = [
                "/q",
                if *name == "unwrap" { "/outer" } else { "/p" },
                "/outer",
            ];
            let expected = [&copy[..], &copy[..], &["/outer"][..]].concat();
            assert_eq!(images(&html), expected, "{name}{html}");
            let side = |word: &str| format!("{}\n{word}\n", source.replace("FILE", "q"));
            let html = diffed(&host, (&side("a"), &[Q]), (&side("b"), &[Q]));
            assert_eq!(images(&html), ["/q", "/q", "/outer"], "{name}{html}");
        }
    }
}

/// A title that an extension copied before the edit names its file by the same numbers.
#[test]
fn a_copied_title_keeps_its_file_when_a_later_transform_changes_the_include() {
    let files: Files = &[
        ("p", "{{ q }}\n\n[t]: /p\n"),
        ("q", "= Hi ![A][r] ![B][t]\n\n[r]: /q\n"),
    ];
    let source = "[r]: /outer\n[t]: /outer\n\nSee </#Hi-A-B>.\n\n{{ p }}\n";
    for (name, edit) in &EDITS[..3] {
        for bundle in [toc(), numbers()] {
            let html = rendered(&edited(host(vec![bundle]), *edit), source, files);
            let links = html.split("<a href=\"#Hi-A-B\"").skip(1);
            for link in links.filter(|link| link.contains("<img")) {
                assert_eq!(images(link).get(..2).unwrap(), ["/q", "/p"], "{name}{html}");
            }
        }
    }
    let html = rendered(&edited(host(vec![toc()]), drop_includes), source, files);
    assert_eq!(images(&html), ["/q", "/p"], "{html}");
}

#[test]
fn equal_copies_of_two_files_keep_their_files_when_a_transform_changes_the_includes() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /a\n"),
        ("b", "{$b}: ![A][r]\n\n[r]: /b\n"),
    ];
    let source =
        "[r]: /outer\n\n{{ a }}\n\n{{ b }}\n\n{{ $a }}\n\n{{ $b }} ![A][r]\n\n> {{ $a }}\n";
    for (name, edit) in EDITS {
        let html = rendered(&edited(host(vec![]), *edit), source, files);
        assert_eq!(images(&html), ["/a", "/b", "/outer", "/a"], "{name}{html}");
    }
}

#[test]
fn a_note_of_an_include_that_a_transform_unwraps_is_written_once() {
    let files: Files = &[(
        "q",
        "{$s}: x[^n]\n\ny[^n]\n\n[^n]: Note ![A][r]\n\n[r]: /q\n",
    )];
    let source = "{{ q }}\n\nHi {{ $s }}\n";
    for edit in [unwrap_includes, strip_include, strip_data] {
        let html = rendered(&edited(host(vec![]), edit), source, files);
        assert_eq!(images(&html), ["/q"], "{html}");
        assert_eq!(html.matches("<li id=\"fn").count(), 1, "{html}");
        assert_eq!(html.matches("role=\"doc-noteref\"").count(), 2, "{html}");
    }
    let html = rendered(&edited(host(vec![]), drop_includes), source, files);
    assert_eq!(images(&html), ["/q"], "{html}");
    assert_eq!(html.matches("role=\"doc-noteref\"").count(), 1, "{html}");
}

/// Puts a copy of the children of each heading in an include in a paragraph before the document.
fn copy_titles(view: &mut Value) {
    let mut titles = Vec::new();
    each(view, &mut |fields| {
        if fields.get("type").is_some_and(|ty| ty == "heading") {
            titles.push(json!({"type": "paragraph", "children": fields["children"]}));
        }
    });
    view["children"]
        .as_array_mut()
        .unwrap()
        .splice(0..0, titles);
}

#[test]
fn a_copy_that_a_transform_takes_out_of_its_own_file_keeps_it() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n= Hi {{ $s }}\n\n{.q}\n[r]: /q\n")];
    let html = rendered(
        &edited(host(vec![]), copy_titles),
        "[r]: /outer\n\n{{ q }}\n",
        files,
    );
    assert_eq!(images(&html), ["/q", "/q"], "{html}");
    assert_eq!(html.matches("class=\"q\"").count(), 2, "{html}");
}

/// Leaves the body of a claimed block only in its slot.
fn strip_fallbacks(view: &mut Value) {
    each(view, &mut |fields| {
        if let Some(fallback) = fields.get_mut("fallback") {
            *fallback = json!([]);
        }
    });
}

#[test]
fn an_include_that_stands_only_in_a_slot_has_its_own_file() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n![B][r]\n\n[r]: /q\n")];
    let source = "[r]: /outer\n\n::: details [T]\n{{ q }}\n:::\n\n{{ $s }} ![C][r]\n";
    for bundles in [vec![details()], vec![details(), numbers()]] {
        let html = rendered(&edited(host(bundles), strip_fallbacks), source, files);
        assert_eq!(images(&html), ["/q", "/q", "/outer"], "{html}");
    }
}
