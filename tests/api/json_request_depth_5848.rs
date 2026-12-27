//! carve-rs#5848: a deeply nested JSON request returns an error, never aborts.

use carve::api::json::{call, call_with_includes};
use carve::api::{self, JsonPatch, MigrateOptions, SourceLayout, TreeReadOptions};
use carve::include::{Cause, Includes, Request};
use serde_json::{Value, json};
use std::sync::Arc;

/// The tree reader's JSON bound (C2-A-171) plus the request envelope.
const REQUEST_DEPTH: usize = 32768 + 3;

fn nested(n: usize) -> String {
    format!("{}0{}", "[".repeat(n), "]".repeat(n))
}

/// A `decodeTree` request whose annotation data holds `n` nested arrays, at
/// request depth `n + 5`.
fn annotated(n: usize) -> String {
    let request = json!({
        "call": "decodeTree",
        "json": r#"{"type":"document","astVersion":"3.0","children":[]}"#,
        "annotations": {"ranges": [{"id": "x",
            "start": {"path": "/children/0", "offset": 0},
            "end": {"path": "/children/0", "offset": 0},
            "data": {"x.foo": "PLACEHOLDER"}}]},
    });
    request.to_string().replace("\"PLACEHOLDER\"", &nested(n))
}

fn reply(response: &str) -> Value {
    serde_json::from_str(response).unwrap()
}

fn too_deep() -> Value {
    json!({"error": {
        "category": "usage",
        "message": "option request: JSON request nesting exceeds the limit",
        "name": "CarveOptionError",
        "option": "request",
        "path": "/request",
        "reason": "invalid-value",
        "status": 2,
    }})
}

fn is_too_deep(response: &str) -> bool {
    reply(response) == too_deep()
}

#[test]
fn the_reproduction_returns_an_error_envelope() {
    for n in [7_000, 100_000] {
        let out = call(&annotated(n));
        let value = reply(&out);
        assert!(value.get("error").is_some(), "{n}: {out}");
        assert!(value.get("ok").is_none(), "{n}: {out}");
    }
    assert!(is_too_deep(&call(&annotated(100_000))));
}

#[test]
fn every_depth_within_the_bound_reads() {
    let shallow = reply(&call(&annotated(1)));
    for n in [
        120, 123, 124, 125, 200, 1_000, 2_000, 2_100, 4_000, 7_000, 16_000, 24_000, 32_000,
    ] {
        assert_eq!(reply(&call(&annotated(n))), shallow, "{n}");
    }
}

#[test]
fn the_limit_is_the_reader_bound_plus_the_envelope() {
    for n in [REQUEST_DEPTH - 6, REQUEST_DEPTH - 5] {
        let out = call(&annotated(n));
        assert!(!is_too_deep(&out), "{n}: {out}");
        assert!(reply(&out).get("error").is_some(), "{n}: {out}");
    }
    assert!(is_too_deep(&call(&annotated(REQUEST_DEPTH - 4))));
}

#[test]
fn every_call_refuses_an_excess_before_dispatch() {
    let deep = nested(100_000);
    for name in [
        "render",
        "parse",
        "format",
        "lint",
        "write",
        "decodeTree",
        "validateTree",
        "applyPatch",
        "diffTree",
        "mergeTree",
        "createSourcePatch",
        "migrateTree",
        "encodeTree",
        "renderView",
        "importProseMirror",
        "unknownCall",
    ] {
        for member in ["tree", "a", "patch", "options", "host", "snapshot"] {
            let request = format!(r#"{{"call":"{name}","{member}":{deep}}}"#);
            assert!(is_too_deep(&call(&request)), "{name} {member}");
        }
    }
    let unterminated = "[".repeat(100_000);
    assert!(is_too_deep(&call(&unterminated)));
}

#[test]
fn a_host_resolver_call_refuses_an_excess() {
    let includes = Includes::new(Arc::new(|_: &carve::include::Request<'_>| {
        Err(Cause::NotFound)
    }));
    assert!(is_too_deep(&call_with_includes(
        &annotated(100_000),
        includes
    )));
}

#[test]
fn a_deep_valid_tree_still_renders_through_a_call() {
    let source = format!("{}a\n", "> ".repeat(199));
    let tree =
        api::encode_tree(&api::parse(source.as_str(), &api::ParseOptions::default()).unwrap());
    let request = format!(r#"{{"call":"render","tree":{tree}}}"#);
    let out = reply(&call(&request));
    let direct = reply(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ));
    assert!(out.get("ok").is_some(), "{out}");
    assert_eq!(out, direct);
}

/// The nesting of a JSON text without brackets in its strings.
fn levels(json: &str) -> usize {
    let (mut depth, mut deepest) = (0, 0);
    for byte in json.bytes() {
        depth += usize::from(matches!(byte, b'[' | b'{'));
        deepest = deepest.max(depth);
        depth -= usize::from(matches!(byte, b']' | b'}'));
    }
    deepest
}

/// The nesting limits start again in each file.
#[test]
fn the_tree_of_a_chain_of_deep_files_reads_back() {
    for (files, quotes, depth) in [(3, 170, 1030), (17, 30, 1058), (3, 199, 1204)] {
        let source = move |file: usize| {
            let quotes = "> ".repeat(quotes);
            if file + 1 < files {
                format!("{quotes}{{{{ {}.crv }}}}\n", file + 1)
            } else {
                format!("{quotes}a\n")
            }
        };
        let includes = Includes::new(Arc::new(move |request: &Request<'_>| {
            let file = request.path.trim_end_matches(".crv").parse();
            let file = file.map_err(|_| Cause::NotFound)?;
            Ok(api::IncludeAnswer::new(
                source(file).into_bytes(),
                request.path.to_string(),
            ))
        }));
        let mut options = api::ParseOptions::default();
        options.includes = Some(includes);
        let tree = api::parse(source(0).as_str(), &options).unwrap();
        let json = api::encode_tree(&tree);
        assert_eq!(levels(&json), depth);
        let read = api::decode_tree(&json, &TreeReadOptions::default()).unwrap();
        assert_eq!(api::encode_tree(&read), json);
    }
}

/// The deepest tree known from one file: a table cell at both nesting limits.
#[test]
fn the_tree_of_a_full_table_cell_reads_back() {
    let quotes = "> ".repeat(200);
    let cell = format!(
        "{}`c`{{.x k=\"v\"}}{}",
        "[".repeat(200),
        "]{.x}".repeat(200)
    );
    let source = format!("{quotes}|= h |\n{quotes}| {cell} |\n");
    let tree = api::parse(source.as_str(), &api::ParseOptions::default()).unwrap();
    let json = api::encode_tree(&tree);
    assert_eq!(levels(&json), 816);
    let read = api::decode_tree(&json, &TreeReadOptions::default()).unwrap();
    assert_eq!(api::encode_tree(&read), json);
}

#[test]
fn the_other_json_text_entry_points_refuse_an_excess() {
    let deep = nested(100_000);
    assert!(api::decode_tree(&deep, &TreeReadOptions::default()).is_err());
    assert!(api::migrate_tree(&deep, &MigrateOptions::default()).is_err());
    assert!(JsonPatch::from_json(&deep).is_err());
    assert!(SourceLayout::from_json(&deep).is_err());
}

#[test]
fn brackets_inside_strings_do_not_count() {
    for source in [
        "[".repeat(100_000),
        format!("\"\\{}", "{".repeat(100_000)),
        format!("\\{}", "[".repeat(100_000)),
    ] {
        let request = json!({"call": "parse", "source": source}).to_string();
        let out = call(&request);
        assert!(!is_too_deep(&out), "{}", &out[..out.len().min(200)]);
    }
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn a_tree_text_past_the_bound_is_refused() {
    let read = |json: &str| match api::decode_tree(json, &TreeReadOptions::default()) {
        Err(api::Error::Tree(error)) => error.reason,
        other => panic!("{:?}", other.is_ok()),
    };
    for (open, close) in [("[", "]"), ("{\"a\":", "}")] {
        let text = |n: usize, m: usize| format!("{}1{}", open.repeat(n), close.repeat(m));
        for n in [1_250, 10_000, 32_768] {
            assert_ne!(read(&text(n, n)), api::TreeErrorReason::TooDeep, "{n}");
        }
        for n in [32_769, 100_000] {
            assert_eq!(read(&text(n, n)), api::TreeErrorReason::TooDeep, "{n}");
            assert_eq!(read(&text(n, 0)), api::TreeErrorReason::TooDeep, "{n}");
        }
    }
}

/// The inserted node stands two levels higher in the tree than in the request.
#[cfg(not(target_family = "wasm"))]
#[test]
fn a_tree_from_a_document_transform_has_the_same_bound() {
    let request = json!({"call": "renderWithDiagnostics", "source": "x", "host": {"documentTransforms": [{
        "name": "ex.a", "after": "/children/0",
        "insert": {"type": "paragraph", "children": [], "data": {"ex.a": "PLACEHOLDER"}},
    }]}});
    for (n, refused) in [(32_764, false), (32_765, true)] {
        let request = request.to_string().replace("\"PLACEHOLDER\"", &nested(n));
        let out = call(&request);
        assert_eq!(
            out.contains("JSON nesting exceeds the reader bound"),
            refused,
            "{n}: {out}"
        );
        assert!(out.contains("extension-transform-failed"), "{n}: {out}");
        assert!(out.contains("<p>x</p>"), "{n}: {out}");
    }
}
