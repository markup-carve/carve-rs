//! carve-rs#6533: the id of a glossary term does not depend on the positions of the tree.

use carve::api::{self, Carve, ParseOptions, RenderOptions};
use carve::include::{Cause, Includes, Request};

fn host() -> Carve {
    let mut host = Carve::new();
    for name in ["carve.glossary", "carve.term"] {
        let options = api::StandardOptions::new().with_renderer(true);
        host.enable_standard(name.parse().unwrap(), options)
            .unwrap();
    }
    host
}

fn parse(host: &Carve, source: &str, positions: bool) -> api::Tree {
    let mut options = ParseOptions::default();
    options.positions = positions;
    options.includes = Some(Includes::new(std::sync::Arc::new(
        |request: &Request<'_>| match request.path {
            "a.crv" => Ok(api::IncludeAnswer::new(
                "::: glossary\n:: A\n: first\n:::\n",
                "a.crv",
            )),
            "b.crv" => Ok(api::IncludeAnswer::new(
                "::: glossary\n:: B\n: second\n:::\n",
                "b.crv",
            )),
            _ => Err(Cause::NotFound),
        },
    )));
    host.parse(source, &options).unwrap()
}

/// The `<dt>` tags of the render, the same with positions on and off.
fn terms(source: &str) -> Vec<String> {
    let host = host();
    let [on, off] = [true, false].map(|positions| {
        host.render_tree(&parse(&host, source, positions), &RenderOptions::default())
            .unwrap()
    });
    assert_eq!(on, off, "{source}");
    on.lines()
        .filter(|line| line.contains("<dt"))
        .map(|line| line.trim().to_string())
        .collect()
}

#[test]
fn each_term_takes_its_own_id() {
    assert_eq!(
        terms(
            "::: glossary\n:: API\n: x\n:: SDK\n: y\n:::\n\n> ::: glossary\n> :: API\n> : z\n> :: CLI\n> : w\n> :::\n"
        ),
        [
            "<dt id=\"gloss-API\">API</dt>",
            "<dt id=\"gloss-SDK\">SDK</dt>",
            "<dt>API</dt>",
            "<dt id=\"gloss-CLI\">CLI</dt>",
        ]
    );
}

/// The terms of two included files start at the same offset.
#[test]
fn the_terms_of_two_included_files_keep_their_ids() {
    assert_eq!(
        terms("{{ a.crv }}\n\n{{ b.crv }}\n"),
        ["<dt id=\"gloss-A\">A</dt>", "<dt id=\"gloss-B\">B</dt>",]
    );
}

/// The glossary behind one that holds a glossary still takes its own ids.
#[test]
fn a_nested_glossary_does_not_shift_the_ids_behind_it() {
    let found = terms(
        ":::: glossary\n:: A\n: x\n\n::: glossary\n:: B\n: y\n:::\n::::\n\n::: glossary\n:: C\n: z\n:::\n",
    );
    assert_eq!(found.first().unwrap(), "<dt id=\"gloss-A\">A</dt>");
    assert_eq!(found.last().unwrap(), "<dt id=\"gloss-C\">C</dt>");
}

/// A supplied tree can hold a glossary in any field of a directive, not only in its children.
#[test]
fn a_glossary_in_a_title_or_in_metadata_does_not_shift_the_ids_behind_it() {
    let host = host();
    for positions in [true, false] {
        let tree = |source: &str| -> serde_json::Value {
            serde_json::from_str(&api::encode_tree(&parse(&host, source, positions))).unwrap()
        };
        // Its own offsets, as in a parsed document.
        let inner = tree(&format!(
            "{}::: glossary\n:: B\n: y\n:::\n",
            "\n".repeat(99)
        ))["children"]
            .take();
        let image = serde_json::json!([
            {"type": "image", "src": "i.png", "alt": "i", "longDescription": inner}
        ]);
        for field in [
            serde_json::json!({"title": image}),
            serde_json::json!({"metadata": {"title": image}}),
            serde_json::json!({"metadata": {"bibliography": {"title": image}}}),
        ] {
            let mut outer =
                tree("::: glossary\n:: A\n: x\n:::\n\n::: glossary\n:: C\n: z\n:::\n\n:term[C]\n");
            let first = outer["children"][0].as_object_mut().unwrap();
            first.extend(field.as_object().unwrap().clone());
            let options = api::TreeReadOptions::default();
            let supplied = api::decode_tree(&outer.to_string(), &options).unwrap();
            let html = host
                .render_tree(&supplied, &RenderOptions::default())
                .unwrap();
            assert!(html.contains("<dt id=\"gloss-A\">A</dt>"), "{html}");
            assert!(
                html.contains("<dt id=\"gloss-C\">C</dt>"),
                "positions {positions}, {field}: {html}"
            );
            assert!(html.contains("href=\"#gloss-C\""), "{html}");
        }
    }
}

#[test]
fn a_diff_keeps_the_ids_with_positions_on_and_off() {
    let host = host();
    let source = |word: &str| format!("{word} :term[API].\n\n::: glossary\n:: API\n: An.\n:::\n");
    for positions in [true, false] {
        let [before, after] = ["Old", "New"].map(|word| parse(&host, &source(word), positions));
        let html = host
            .render_diff(&before, &after, &RenderOptions::default())
            .unwrap();
        assert!(html.contains("<dt id=\"gloss-API\">API</dt>"), "{html}");
        assert!(
            html.contains("<a href=\"#gloss-API\" class=\"term\">"),
            "{html}"
        );
    }
}

/// Carve has no spelling for the id of a term, but a supplied tree can hold one.
#[test]
fn an_authored_id_of_a_term_stays() {
    let host = host();
    let source = ":term[B]\n\n::: glossary\n:: A\n: x\n:: B\n: y\n:::\n";
    let text = api::encode_tree(&parse(&host, source, false));
    let mut tree: serde_json::Value = serde_json::from_str(&text).unwrap();
    let terms = tree.pointer_mut("/children/1/children/0/children").unwrap();
    assert_eq!(terms[2]["type"], "definition_term", "{terms}");
    terms[2]["attrs"] = serde_json::json!({"id": "own"});
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    let html = host.render_tree(&tree, &RenderOptions::default()).unwrap();
    assert!(html.contains("<dt id=\"gloss-A\">A</dt>"), "{html}");
    assert!(html.contains("<dt id=\"own\">B</dt>"), "{html}");
    assert!(html.contains("href=\"#own\""), "{html}");
}
