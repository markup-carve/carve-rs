//! C2-A-173, C2-N-093: a render loss on a node of a snippet copy is placed at
//! the definition node it came from, and an authored node keeps its index in
//! the tree when a copy of several nodes stands before it (carve#7791).

use carve::options::RenderOptions;

/// A render loss: its code, tree path and byte range.
type Loss = (String, Option<String>, Option<(u32, u32)>);

fn losses(input: &str, options: &RenderOptions) -> Vec<Loss> {
    carve::render_with_diagnostics(input, options)
        .diagnostics
        .iter()
        .filter(|d| d.channel == "render-loss")
        .map(|d| {
            (
                d.code.to_string(),
                d.path.clone(),
                d.pos.map(|p| (p.start_offset, p.end_offset)),
            )
        })
        .collect()
}

fn tree_losses(input: &str) -> Vec<(String, Option<String>)> {
    let tree = carve::parse(input).unwrap();
    carve::render_tree_with_diagnostics(&tree, &RenderOptions::default())
        .unwrap()
        .diagnostics
        .iter()
        .filter(|d| d.channel == "render-loss")
        .map(|d| (d.code.to_string(), d.path.clone()))
        .collect()
}

fn one(code: &str, path: &str, range: (u32, u32)) -> Vec<Loss> {
    vec![(code.to_string(), Some(path.to_string()), Some(range))]
}

#[test]
fn copied_node_is_placed_at_its_definition_node() {
    let input = "{$v}{c}: []{data-carve-raw=l}\n{{ $v }}\n";
    assert_eq!(
        losses(input, &RenderOptions::default()),
        one(
            "carrier-attribute-dropped",
            "/children/0/children/0",
            (12, 28)
        )
    );
}

#[test]
fn authored_node_after_a_copy_keeps_its_tree_index() {
    let input = "{$v}: *a* `b` c\n\nx {{ $v }} [y](javascript:c)\n";
    assert_eq!(
        losses(input, &RenderOptions::default()),
        one(
            "destination-denied",
            "/children/1/children/3/href",
            (32, 44)
        )
    );
    assert_eq!(
        tree_losses(input),
        vec![(
            "destination-denied".to_string(),
            Some("/children/1/children/3/href".to_string())
        )]
    );
}

#[test]
fn unused_definition_reports_nothing() {
    for roundtrip in [false, true] {
        let mut options = RenderOptions::default();
        options.roundtrip = roundtrip;
        assert_eq!(
            losses("{$v}: []{data-carve-raw=l}\n\nx\n", &options),
            vec![]
        );
        assert_eq!(
            losses("{$v}: [y]{href=javascript:c}\n\nx\n", &options),
            vec![]
        );
    }
}

#[test]
fn every_copy_is_placed_at_the_same_definition_node() {
    let mut options = RenderOptions::default();
    options.roundtrip = true;
    let found = losses(
        "{$v}: [y](javascript:c)\n\nx {{ $v }} y {{ $v }}\n",
        &options,
    );
    assert_eq!(
        found,
        [
            one(
                "destination-denied",
                "/children/0/children/0/href",
                (10, 22)
            ),
            one(
                "destination-denied",
                "/children/0/children/0/href",
                (10, 22)
            ),
        ]
        .concat()
    );
}

#[test]
fn nested_copy_is_placed_at_the_inner_definition() {
    let input = "{$w}: [y](javascript:c)\n\n{$v}: *a* {{ $w }}\n\n> x {{ $v }} [z](javascript:d)\n";
    assert_eq!(
        losses(input, &RenderOptions::default()),
        [
            one(
                "destination-denied",
                "/children/0/children/0/href",
                (10, 22)
            ),
            one(
                "destination-denied",
                "/children/2/children/0/children/3/href",
                (62, 74)
            ),
        ]
        .concat()
    );
}

#[test]
fn carrier_on_a_wrapper_is_placed_at_the_use() {
    let input = "{$v}{data-carve-raw=z}: *a*\n\nx {{ $v }}\n";
    assert_eq!(
        losses(input, &RenderOptions::default()),
        one(
            "carrier-attribute-dropped",
            "/children/1/children/1",
            (31, 39)
        )
    );
}

#[test]
fn a_host_renderer_runs_once_when_a_snippet_has_a_loss() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let calls = std::sync::Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let mut options = RenderOptions::default();
    options.code_block_renderer = Some(carve::api::CodeBlockRenderer::new(move |_| {
        seen.fetch_add(1, Ordering::SeqCst);
        None
    }));
    let input = "{$v}: [y](javascript:c)\n\nx {{ $v }}\n\n```txt\nhi\n```\n";
    let found = losses(input, &options);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "destination-denied");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

fn with_include() -> RenderOptions {
    let sources: std::collections::HashMap<String, Vec<u8>> = [(
        "c.crv".to_string(),
        b"i [k](javascript:k)\n\nj []{data-carve-raw=r}\n".to_vec(),
    )]
    .into_iter()
    .collect();
    let mut options = RenderOptions::default();
    options.includes = Some(carve::api::Includes::new(std::sync::Arc::new(
        move |request: &carve::api::Request<'_>| {
            (sources
                .get(request.path)
                .cloned()
                .map(|bytes| (bytes, request.path.to_string()))
                .ok_or(carve::api::Cause::NotFound))
            .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
        },
    )));
    options
}

#[test]
fn flattened_include_keeps_tree_paths_of_a_supplied_tree() {
    let options = with_include();
    let input = "a [z](javascript:g)\n\n{{ c.crv }}\n\nb [z](javascript:h)\n";
    let tree: serde_json::Value = serde_json::from_str(&carve::tree_json(input, &options)).unwrap();
    let read = carve::reader::read_tree_value(tree).unwrap();
    let mut paths: Vec<_> = carve::render_tree_with_diagnostics(read.document(), &options)
        .unwrap()
        .diagnostics
        .iter()
        .filter(|d| d.channel == "render-loss")
        .map(|d| (d.code.to_string(), d.path.clone().unwrap_or_default()))
        .collect();
    let expected = [
        ("destination-denied", "/children/0/children/1/href"),
        (
            "destination-denied",
            "/children/1/children/0/children/1/href",
        ),
        (
            "carrier-attribute-dropped",
            "/children/1/children/1/children/1",
        ),
        ("destination-denied", "/children/2/children/1/href"),
    ];
    let mut expected: Vec<_> = expected
        .iter()
        .map(|(code, path)| ((*code).to_string(), (*path).to_string()))
        .collect();
    paths.sort();
    expected.sort();
    assert_eq!(paths, expected);
}

#[test]
fn flattened_include_keeps_tree_paths() {
    let options = with_include();
    let input = "a [z](javascript:g)\n\n{{ c.crv }}\n\nb {{ $v }} [z](javascript:h)\n";
    let mut paths: Vec<_> = losses(input, &options)
        .into_iter()
        .map(|(code, path, _)| (code, path.unwrap_or_default()))
        .collect();
    let expected = [
        ("snippet-unresolved", "/children/2/children/1"),
        ("destination-denied", "/children/0/children/1/href"),
        (
            "destination-denied",
            "/children/1/children/0/children/1/href",
        ),
        (
            "carrier-attribute-dropped",
            "/children/1/children/1/children/1",
        ),
        ("destination-denied", "/children/2/children/3/href"),
    ];
    paths.sort();
    let mut expected: Vec<_> = expected
        .iter()
        .map(|(code, path)| ((*code).to_string(), (*path).to_string()))
        .collect();
    expected.sort();
    assert_eq!(paths, expected);
}
