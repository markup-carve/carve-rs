//! C2-N-092: a snippet copy resolves in the file of its definition, whatever a document transform does to the view.

use crate::titles_8925::{
    Files, details, diffed, host, images, numbers, parsed, rendered, toc, without_positions,
};
use carve::api::{
    Carve, DocumentTransform, Error, Extension, ExtensionDeclaration, RenderOptions, Tree,
    TreeReadOptions, decode_tree, encode_tree,
};
use carve::options::Profile;
use serde_json::{Value, json};

pub const Q: (&str, &str) = ("q", "{$s}: ![A][r]\n\n[r]: /q\n");

/// Edits the JSON of a view.
pub struct Edit(pub fn(&mut Value));

impl DocumentTransform for Edit {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut view: Value = serde_json::from_str(&encode_tree(&view)).unwrap();
        (self.0)(&mut view);
        decode_tree(&view.to_string(), &TreeReadOptions::default())
    }
}

pub fn edited(mut host: Carve, edit: fn(&mut Value)) -> Carve {
    let declaration = ExtensionDeclaration::new("x.edit", "1");
    host.register_extension(Extension::new(declaration).with_transform(Edit(edit)))
        .unwrap();
    host
}

/// Calls `f` with every object of the JSON.
pub fn each(value: &mut Value, f: &mut dyn FnMut(&mut serde_json::Map<String, Value>)) {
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

pub fn is_include(node: &Value) -> bool {
    node["type"] == "include"
}

/// Removes every include at the top level.
pub fn drop_includes(view: &mut Value) {
    view["children"]
        .as_array_mut()
        .unwrap()
        .retain(|node| !is_include(node));
}

/// Puts the blocks of every include at the top level in its place.
pub fn unwrap_includes(view: &mut Value) {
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

pub fn strip_data(view: &mut Value) {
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
    for (name, edit) in EDITS.iter().filter(|(name, _)| *name != "unwrap") {
        for bundle in [toc(), numbers()] {
            let html = rendered(&edited(host(vec![bundle]), *edit), source, files);
            let links = html.split("<a href=\"#Hi-A-B\"").skip(1);
            let links: Vec<_> = links.filter(|link| link.contains("<img")).collect();
            assert!(!links.is_empty(), "{name}{html}");
            for link in links {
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

/// Moves the last block of the document into the first include.
fn move_into_include(view: &mut Value) {
    let blocks = view["children"].as_array_mut().unwrap();
    let last = blocks.pop().unwrap();
    let include = blocks.iter_mut().find(|node| is_include(node)).unwrap();
    include["children"].as_array_mut().unwrap().push(last);
}

#[test]
fn a_copy_of_the_document_keeps_its_file_in_an_include() {
    let files: Files = &[("q", "Text\n\n[r]: /q\n")];
    let source = "{$s}: ![A][r]\n\n[r]: /outer\n\n{{ q }}\n\nHi {{ $s }}\n";
    let html = rendered(&edited(host(vec![]), move_into_include), source, files);
    assert_eq!(images(&html), ["/outer"], "{html}");
}

/// Removes the `data` of every node in the first paragraph that holds an image.
fn strip_first_paragraph(view: &mut Value) {
    let blocks = view["children"].as_array_mut().unwrap();
    let mut blocks = blocks.iter_mut();
    let first =
        blocks.find(|node| node["type"] == "paragraph" && node.to_string().contains("\"image\""));
    strip_data(first.unwrap());
}

fn drop_first_paragraph_and_strip(view: &mut Value) {
    let blocks = view["children"].as_array_mut().unwrap();
    let first = blocks
        .iter()
        .position(|node| node["type"] == "paragraph")
        .unwrap();
    blocks.remove(first);
    strip_data(view);
}

#[test]
fn a_copy_that_loses_its_name_alone_gets_it_back() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /a\n"),
        ("b", "{$b}: ![A][r]\n\n[r]: /b\n"),
    ];
    let source =
        "[r]: /outer\n\n{{ a }}\n\n{{ b }}\n\n{{ $a }}\n\n{{ $b }}\n\n{{ $a }}\n\n![A][r]\n";
    let html = rendered(&edited(host(vec![]), strip_first_paragraph), source, files);
    assert_eq!(images(&html), ["/a", "/b", "/a", "/outer"], "{html}");
    // What is authored in the document stays apart from the copies, also where a copy is gone.
    let source = "[r]: /outer\n\n{{ a }}\n\n{{ $a }}\n\n![A][r]\n\n{{ $a }}\n";
    let host = edited(host(vec![]), drop_first_paragraph_and_strip);
    let html = rendered(&host, source, files);
    assert_eq!(images(&html), ["/outer", "/a"], "{html}");
}

#[test]
fn two_transforms_in_a_row_keep_the_files() {
    let source = "[r]: /outer\n\n{{ q }}\n\n= Hi {{ $s }}\n\nSee </#Hi-A>\n";
    for (first, edit) in EDITS {
        for (second, next) in EDITS {
            let mut host = edited(host(vec![toc(), numbers()]), *edit);
            let declaration = ExtensionDeclaration::new("x.next", "1");
            let next = Extension::new(declaration).with_transform(Edit(*next));
            host.register_extension(next).unwrap();
            let html = rendered(&host, source, &[Q]);
            assert_eq!(images(&html), ["/q"; 3], "{first}, {second}{html}");
        }
    }
}

#[test]
fn an_include_that_a_transform_removed_is_not_written() {
    let source = "{{ q }}\n\n= Hi {{ $s }}\n";
    for bundles in [vec![], vec![numbers()]] {
        let host = edited(host(bundles), drop_includes);
        let tree = parsed(&host, source, &[Q]);
        for profile in [
            Profile::Full,
            Profile::Article,
            Profile::Comment,
            Profile::Minimal,
        ] {
            for roundtrip in [false, true] {
                let mut options = RenderOptions::default();
                (options.profile, options.roundtrip) = (profile, roundtrip);
                let rendered = host.render_tree_with_diagnostics(&tree, &options).unwrap();
                assert!(!rendered.html.contains("{{"), "{}", rendered.html);
                let lost = rendered.diagnostics.iter().any(|entry| {
                    format!("{:?}", entry.code)
                        .to_lowercase()
                        .contains("include")
                });
                assert!(!lost, "{:?}", rendered.diagnostics);
            }
        }
    }
}

fn swap_last_and_strip(view: &mut Value) {
    strip_data(view);
    let blocks = view["children"].as_array_mut().unwrap();
    let last = blocks.len() - 1;
    blocks.swap(last - 1, last);
}

#[test]
fn copies_that_change_places_keep_their_files() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /a\n"),
        ("b", "{$b}: ![B][r]\n\n[r]: /b\n"),
    ];
    let source = "[r]: /outer\n\n{{ a }}\n\n{{ b }}\n\n{{ $a }}\n\n{{ $b }}\n";
    let html = rendered(&edited(host(vec![]), swap_last_and_strip), source, files);
    assert_eq!(images(&html), ["/b", "/a"], "{html}");
}

pub fn drop_first_include_and_strip(view: &mut Value) {
    strip_data(view);
    let blocks = view["children"].as_array_mut().unwrap();
    let first = blocks.iter().position(is_include).unwrap();
    blocks.remove(first);
}

#[test]
fn an_include_that_is_left_does_not_stand_for_an_equal_one() {
    let host = edited(host(vec![toc()]), drop_first_include_and_strip);
    let files: Files = &[
        ("p1", "{{ q }}\n\n[t]: /p1\n"),
        ("p2", "{{ q }}\n\n[t]: /p2\n"),
        ("q", "{$s}: ![B][t]\n"),
    ];
    let html = rendered(&host, "{{ p1 }}\n\n{{ p2 }}\n\n{{ $s }}\n", files);
    assert_eq!(images(&html), ["/p1"], "{html}");
    let files: Files = &[("q", "= Hi ![A][r]\n\n[r]: /q\n")];
    let source = "[r]: /outer\n\n{{ q }}\n\n{{ q }}\n";
    let tree = parsed(&host, source, files);
    for tree in [without_positions(&tree), tree] {
        let html = host.render_tree(&tree, &RenderOptions::default()).unwrap();
        assert_eq!(images(&html), ["/q"; 3], "{html}");
    }
}

fn unwrap_includes_without_positions(view: &mut Value) {
    unwrap_includes(view);
    each(view, &mut |fields| {
        fields.remove("pos");
    });
}

#[test]
fn a_note_of_an_unwrapped_include_stays_the_note_of_its_copies() {
    let source = "[^n]: outer\n\n{{ q }}\n\n{{ $s }}\n";
    let files: Files = &[("q", "{$s}: Hi[^n]\n\n[^n]: inner\n")];
    let html = rendered(&edited(host(vec![]), unwrap_includes), source, files);
    assert!(html.contains("inner") && !html.contains("outer"), "{html}");
    let files: Files = &[("q", "{$s}: x[^n]\n\ny[^n]\n\n[^n]: Note\n")];
    let host = edited(host(vec![]), unwrap_includes_without_positions);
    let html = rendered(&host, "{{ q }}\n\n{{ $s }}\n", files);
    assert_eq!(html.matches("<li id=\"fn").count(), 1, "{html}");
}

/// Moves the first include into the second.
fn nest_first_include(view: &mut Value) {
    let blocks = view["children"].as_array_mut().unwrap();
    let first = blocks.iter().position(is_include).unwrap();
    let moved = blocks.remove(first);
    let second = blocks.iter_mut().find(|node| is_include(node)).unwrap();
    second["children"].as_array_mut().unwrap().push(moved);
}

#[test]
fn an_include_that_moved_into_a_removed_one_comes_back() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /q\n"), ("p", "Text\n")];
    let mut host = edited(host(vec![]), nest_first_include);
    let declaration = ExtensionDeclaration::new("x.next", "1");
    let next = Extension::new(declaration).with_transform(Edit(drop_includes));
    host.register_extension(next).unwrap();
    let html = rendered(
        &host,
        "[r]: /outer\n\n{{ q }}\n\n{{ p }}\n\n{{ $s }}\n",
        files,
    );
    assert_eq!(images(&html), ["/q"], "{html}");
}

pub fn strip_data_and_positions(view: &mut Value) {
    each(view, &mut |fields| {
        fields.remove("data");
        fields.remove("pos");
    });
}

fn drop_first_include_and_strip_all(view: &mut Value) {
    drop_first_include_and_strip(view);
    strip_data_and_positions(view);
}

#[test]
fn files_stay_when_a_transform_removes_the_positions_too() {
    let host_of = |edit| edited(host(vec![]), edit);
    let source = "[r]: /outer\n\n{{ q }}\n\n![A][r]\n\n{{ $s }}\n";
    let html = rendered(&host_of(strip_data_and_positions), source, &[Q]);
    assert_eq!(images(&html), ["/outer", "/q"], "{html}");
    let files: Files = &[
        ("p1", "{{ q }}\n\n[t]: /p1\n"),
        ("p2", "{{ q }}\n\n[t]: /p2\n"),
        ("q", "{$s}: ![B][t]\n"),
    ];
    let source = "{{ p1 }}\n\n{{ p2 }}\n\n{{ $s }}\n";
    let html = rendered(&host_of(drop_first_include_and_strip_all), source, files);
    assert_eq!(images(&html), ["/p1"], "{html}");
}

/// Puts the blocks of every include in its place and edits what the definitions say.
fn unwrap_and_edit(view: &mut Value) {
    unwrap_includes(view);
    each(view, &mut |fields| {
        let edited = match fields.get("type").and_then(Value::as_str) {
            Some("text") => ("value", "Original", "Edited"),
            Some("link_reference_definition") => ("href", "/old", "/edited"),
            Some("abbreviation_def") => ("expansion", "Original", "Edited"),
            _ => return,
        };
        if let Some(Value::String(text)) = fields.get_mut(edited.0) {
            *text = text.replace(edited.1, edited.2);
        }
    });
}

fn unwrap_edit_and_strip_positions(view: &mut Value) {
    unwrap_and_edit(view);
    each(view, &mut |fields| {
        fields.remove("pos");
    });
}

#[test]
fn an_edit_of_a_definition_that_a_transform_moves_out_of_an_include_stays() {
    let files: Files = &[
        (
            "q",
            "{$s}: x[^n] ![A][r] HTML\n\ny[^n]\n\n[^n]: Original\n\n[r]: /old\n\n*[HTML]: Original\n",
        ),
        ("p", "{{ q }}\n"),
    ];
    for file in ["q", "p"] {
        let source = format!("{{{{ {file} }}}}\n\nHi {{{{ $s }}}}\n");
        for edit in [unwrap_and_edit, unwrap_edit_and_strip_positions] {
            // The outer include is unwrapped twice, so that the definitions reach the document.
            let mut host = edited(host(vec![]), edit);
            let declaration = ExtensionDeclaration::new("x.next", "1");
            let next = Extension::new(declaration).with_transform(Edit(edit));
            host.register_extension(next).unwrap();
            let html = rendered(&host, &source, files);
            assert_eq!(images(&html), ["/edited"], "{file}{html}");
            assert_eq!(html.matches("<li id=\"fn").count(), 1, "{file}{html}");
            assert!(!html.contains("Original"), "{file}{html}");
        }
    }
}

#[test]
fn a_definition_of_the_document_at_the_same_place_is_not_the_moved_one() {
    let files: Files = &[("q", "[^n]: inner\n\n{$s}: Hi[^n]\n")];
    let source = "[^n]: outer\n\n{{ q }}\n\n{{ $s }}\n";
    for edit in [drop_includes, unwrap_and_edit] {
        let html = rendered(&edited(host(vec![]), edit), source, files);
        assert!(html.contains("inner") && !html.contains("outer"), "{html}");
    }
}

#[test]
fn an_include_that_a_transform_removed_is_not_written_in_a_diff() {
    let side = |word: &str| format!("{{{{ q }}}}\n\n{word} {{{{ $s }}}}\n");
    for edit in [drop_includes, unwrap_includes] {
        let host = edited(host(vec![]), edit);
        let (old, next) = (side("Hi"), side("Hello"));
        let (old, next) = (parsed(&host, &old, &[Q]), parsed(&host, &next, &[Q]));
        for profile in [
            Profile::Full,
            Profile::Article,
            Profile::Comment,
            Profile::Minimal,
        ] {
            let mut options = RenderOptions::default();
            options.profile = profile;
            let html = host.render_diff(&old, &next, &options).unwrap();
            assert!(html.contains("Hello") && !html.contains("{{"), "{html}");
        }
    }
}

fn swap_first_two_and_strip(view: &mut Value) {
    strip_data(view);
    view["children"].as_array_mut().unwrap().swap(0, 1);
}

#[test]
fn a_copy_that_changes_places_with_an_equal_node_of_the_document_keeps_its_file() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n{.q}\n[r]: /u\n")];
    for source in [
        "{{ $s }}\n\n![A][r]\n\n[r]: /u\n\n{{ q }}\n",
        "![A][r]\n\n{{ $s }}\n\n[r]: /u\n\n{{ q }}\n",
    ] {
        let html = rendered(
            &edited(host(vec![]), swap_first_two_and_strip),
            source,
            files,
        );
        let classes: Vec<_> = html
            .split("<img")
            .skip(1)
            .map(|image| image.contains("class=\"q\""))
            .collect();
        let copy_first = source.starts_with("{{");
        assert_eq!(classes, [!copy_first, copy_first], "{html}");
    }
}

#[test]
fn definitions_at_the_same_place_of_two_files_stay_apart_when_a_transform_unwraps_both() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /a\n"),
        ("b", "{$b}: ![A][r]\n\n[r]: /b\n"),
        ("c", "{$a}: ![A][r]\n\n[r]: /old/a\n"),
        ("d", "{$b}: ![A][r]\n\n[r]: /old/b\n"),
    ];
    for (source, expected) in [
        ("{{ a }}\n\n{{ b }}", ["/a", "/b"]),
        ("{{ c }}\n\n{{ d }}", ["/edited/a", "/edited/b"]),
    ] {
        let source = format!("{source}\n\n{{{{ $a }}}}\n\n{{{{ $b }}}}\n");
        let html = rendered(&edited(host(vec![]), unwrap_and_edit), &source, files);
        assert_eq!(images(&html), expected, "{html}");
    }
}

#[test]
fn a_definition_of_a_dropped_include_hides_an_equal_one_further_out() {
    let files: Files = &[
        ("p", "{{ q }}\n\n[r]: /p\n\n[^n]: p\n"),
        ("q", "{$s}: ![A][r] x[^n]\n\n[r]: /q\n\n[^n]: same\n"),
    ];
    let source = "[r]: /q\n\n[^n]: same\n\n{{ p }}\n\n{{ $s }}\n";
    let html = rendered(&edited(host(vec![]), drop_includes), source, files);
    assert_eq!(images(&html), ["/q"], "{html}");
    assert!(html.contains("same") && !html.contains("<p>p"), "{html}");
}

#[test]
fn the_first_of_two_definitions_still_wins_when_a_transform_unwraps_the_include() {
    let files: Files = &[(
        "q",
        "{$s}: ![A][r] x[^n]\n\n[r]: /first\n[r]: /second\n\n[^n]: First\n\n[^n]: Second\n",
    )];
    let source = "{{ q }}\n\n{{ $s }}\n";
    for edit in [unwrap_includes, unwrap_includes_without_positions] {
        let html = rendered(&edited(host(vec![]), edit), source, files);
        assert_eq!(images(&html), ["/first"], "{html}");
        assert!(html.contains("First") && !html.contains("Second"), "{html}");
    }
}

fn strip_data_and_first_image_position(view: &mut Value) {
    strip_data(view);
    let mut first = true;
    each(view, &mut |fields| {
        if first && fields.get("type").is_some_and(|ty| ty == "image") {
            fields.remove("pos");
            first = false;
        }
    });
}

#[test]
fn an_image_of_the_document_that_loses_its_position_stays_one_of_the_document() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n{.q}\n[r]: /u\n")];
    let source = "![A][r]\n\n{{ $s }}\n\n![A][r]\n\n[r]: /u\n\n{{ q }}\n";
    let html = rendered(
        &edited(host(vec![]), strip_data_and_first_image_position),
        source,
        files,
    );
    let classes: Vec<_> = html
        .split("<img")
        .skip(1)
        .map(|image| image.contains("class=\"q\""))
        .collect();
    assert_eq!(classes, [false, true, false], "{html}");
}

/// Drops the first include of what an unwrapped include held, and edits the rest.
fn unwrap_drop_and_edit(view: &mut Value) {
    unwrap_includes(view);
    drop_includes(view);
    unwrap_and_edit(view);
}

fn unwrap_drop_edit_and_strip_positions(view: &mut Value) {
    unwrap_drop_and_edit(view);
    each(view, &mut |fields| {
        fields.remove("pos");
    });
}

#[test]
fn an_edited_definition_is_not_taken_for_that_of_another_file() {
    let files: Files = &[
        (
            "q",
            "{$s}: ![A][r] x[^n]\n\n[r]: /old/q\n\n[^n]: Original q\n",
        ),
        ("p", "{{ a }}\n\n{$p}: ![P][r]\n\n[r]: /old/p\n"),
        ("a", "{$a}: ![A][r]\n\n[r]: /old/a\n"),
    ];
    let source = "{{ q }}\n\n{{ $s }}\n\n[r]: /old/host\n\n[^n]: Original host\n";
    for edit in [unwrap_and_edit, unwrap_edit_and_strip_positions] {
        let html = rendered(&edited(host(vec![]), edit), source, files);
        assert_eq!(images(&html), ["/edited/q"], "{html}");
        assert!(
            html.contains("Edited q") && !html.contains("host"),
            "{html}"
        );
    }
    let source = "{{ p }}\n\n{{ $a }}\n\n{{ $p }}\n";
    for edit in [unwrap_drop_and_edit, unwrap_drop_edit_and_strip_positions] {
        let html = rendered(&edited(host(vec![]), edit), source, files);
        assert_eq!(images(&html)[0], "/old/a", "{html}");
        assert!(images(&html)[1].ends_with("/p"), "{html}");
    }
}

#[test]
fn an_edit_stays_when_a_transform_keeps_one_of_two_includes_of_a_file() {
    let files: Files = &[
        ("p", "{{ q }}\n"),
        (
            "q",
            "{$s}: x[^n] ![A][r]\n\ny[^n]\n\n[^n]: Original\n\n[r]: /old\n",
        ),
    ];
    let source = "{{ q }}\n\n{{ p }}\n\n{{ $s }}\n";
    for edit in [unwrap_drop_and_edit, unwrap_drop_edit_and_strip_positions] {
        let html = rendered(&edited(host(vec![]), edit), source, files);
        assert_eq!(images(&html), ["/edited"], "{html}");
        assert_eq!(html.matches("<li id=\"fn").count(), 1, "{html}");
        assert!(!html.contains("Original"), "{html}");
    }
}

fn unwrap_edit_strip_and_define(view: &mut Value) {
    unwrap_edit_and_strip_positions(view);
    let new = json!({"type": "link_reference_definition", "namespace": "link", "key": "r", "href": "/new"});
    view["children"].as_array_mut().unwrap().insert(0, new);
}

#[test]
fn a_definition_that_a_transform_adds_is_not_taken_for_an_edited_one() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /old\n")];
    let host = edited(host(vec![]), unwrap_edit_strip_and_define);
    let html = rendered(&host, "{{ q }}\n\n{{ $s }}\n", files);
    assert_eq!(images(&html), ["/old"], "{html}");
}
