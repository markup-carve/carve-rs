//! Canonical source for seven 0.1 trees migrated to identical 3.0 trees (carve#6943).

use carve::api::{self, Carve, WriteOptions};
use serde_json::Value;
use serde_json::json;

#[test]
fn migrated_trees_choose_the_shared_canonical_spelling() {
    let rows: Vec<Value> =
        serde_json::from_str(include_str!("../data/migrated-writer-6943.json")).unwrap();
    let mut differences = Vec::new();
    for row in rows {
        let id = row["id"].as_str().unwrap();
        let tree =
            api::decode_tree(&row["tree"].to_string(), &api::TreeReadOptions::default()).unwrap();
        let output = Carve::new()
            .write(&tree, &WriteOptions::default())
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        if output != row["source"].as_str().unwrap() {
            differences.push(format!(
                "{id}: expected {:?}, got {:?}",
                row["source"], output
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn bracket_spelling_follows_a_paragraph_into_quotes_and_lists() {
    let rows: Vec<Value> =
        serde_json::from_str(include_str!("../data/migrated-writer-6943.json")).unwrap();
    let paragraph = rows[1]["tree"]["children"][0].clone();
    let source = rows[1]["source"].as_str().unwrap();
    for (block, prefix) in [
        (
            json!({"type":"block_quote","children":[paragraph.clone()]}),
            "> ",
        ),
        (
            json!({"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight",
                "children":[{"type":"list_item","children":[paragraph]}]}),
            "- ",
        ),
    ] {
        let document = json!({"type":"document","astVersion":"3.0","children":[block]});
        let tree =
            api::decode_tree(&document.to_string(), &api::TreeReadOptions::default()).unwrap();
        let output = Carve::new().write(&tree, &WriteOptions::default()).unwrap();
        assert_eq!(output, format!("{prefix}{source}"));
    }
}

/// CC-2629 (C2-W-088, C2-W-091): the prune keeps the escape of every opener of a reported star kind, the one
/// after the soft break included; a block holding a reference is left to the prune (carve-js#5796).
#[test]
fn reported_star_kind_keeps_the_star_after_a_soft_break() {
    let paragraph = json!({"type":"paragraph","children":[{"type":"strong","children":[
        {"type":"emphasis","children":[
            {"type":"text","value":"*/"},{"type":"soft_break"},{"type":"text","value":"/*"}]}]}]});
    let quote = json!({"type":"block_quote","children":[paragraph.clone()]});
    let list = json!({"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight",
        "children":[{"type":"list_item","children":[paragraph.clone()]}]});
    let mut referenced = paragraph.clone();
    referenced["children"].as_array_mut().unwrap().extend([
        json!({"type":"text","value":" "}),
        json!({"type":"link","href":"/u","key":"k","namespace":"link","refForm":"collapsed",
            "children":[{"type":"text","value":"k"}]}),
    ]);
    let definition =
        json!({"type":"link_reference_definition","href":"/u","key":"k","namespace":"link"});
    for (blocks, expected) in [
        (vec![paragraph], "{*{/\\*/\n/\\*/}*}\n"),
        (vec![quote], "> {*{/\\*/\n> /\\*/}*}\n"),
        (vec![list], "- {*{/\\*/\n  /\\*/}*}\n"),
        (
            vec![referenced, definition],
            "{*{/\\*/\n/\\*/}*} [k][]\n\n[k]: /u\n",
        ),
    ] {
        let document = json!({"type":"document","astVersion":"3.0","children":blocks});
        let tree =
            api::decode_tree(&document.to_string(), &api::TreeReadOptions::default()).unwrap();
        let output = Carve::new().write(&tree, &WriteOptions::default()).unwrap();
        assert_eq!(output, expected);
    }
}
