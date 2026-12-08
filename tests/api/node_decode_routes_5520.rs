//! Every spec tree decodes to the same owned document whatever the key order (carve-rs#5520).

use carve::ast::owned::Document;

fn unbounded<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, serde_json::Error> {
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    T::deserialize(&mut de)
}

fn trees() -> Vec<(String, serde_json::Value)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/spec-trees");
    let mut out = Vec::new();
    for name in [
        "examples-html.json",
        "examples-includes.json",
        "examples-syntax-blocks.json",
        "examples-syntax-inline.json",
        "examples-writer.json",
        "metadata-blocks.json",
        "nodes.json",
        "positions.json",
        "refused.json",
    ] {
        let text = std::fs::read_to_string(format!("{dir}/{name}")).expect("fixture");
        let file: serde_json::Value = unbounded(&text).expect("fixture JSON");
        for entry in file["trees"].as_array().expect("trees") {
            let mut tree = entry["tree"].clone();
            if let Some(map) = tree.as_object_mut() {
                map.remove("type");
                out.push((format!("{name} {}", entry["id"]), tree));
            }
        }
    }
    out
}

/// The JSON text of `v` with every object's keys in reverse order.
fn reversed(v: &serde_json::Value, out: &mut String) {
    match v {
        serde_json::Value::Object(map) => {
            out.push('{');
            for (i, (k, v)) in map.iter().rev().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).expect("key"));
                out.push(':');
                reversed(v, out);
            }
            out.push('}');
        }
        serde_json::Value::Array(items) => {
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                reversed(v, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

fn decoded(r: Result<Document, serde_json::Error>) -> Result<Document, String> {
    r.map_err(|e| e.to_string())
}

fn same_tree_from_every_route() {
    let trees = trees();
    assert!(trees.len() > 700, "{}", trees.len());
    let mut ok = 0;
    for (id, tree) in &trees {
        let sorted = decoded(carve::ast::owned::wire::from_value::<Document>(
            tree.clone(),
        ));
        let text = decoded(
            unbounded::<carve::ast::owned::wire::De<Document>>(&tree.to_string()).map(|d| d.0),
        );
        let mut rev = String::new();
        reversed(tree, &mut rev);
        let rev = decoded(unbounded::<carve::ast::owned::wire::De<Document>>(&rev).map(|d| d.0));
        for (route, other) in [("text", &text), ("reversed", &rev)] {
            assert_eq!(
                sorted.is_ok(),
                other.is_ok(),
                "{id} {route}: {sorted:?} vs {other:?}"
            );
            if let (Ok(a), Ok(b)) = (&sorted, other) {
                assert_eq!(a, b, "{id} {route}");
            }
        }
        if let Ok(doc) = sorted {
            let back = carve::ast::owned::wire::to_value(&doc).expect("encode");
            assert_eq!(
                decoded(carve::ast::owned::wire::from_value::<Document>(back)),
                Ok(doc),
                "{id}"
            );
            ok += 1;
        }
    }
    assert!(ok > 700, "{ok}");
}

#[test]
fn every_key_order_decodes_the_same_tree() {
    // The fixture trees nest deeper than the default test stack allows.
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(same_tree_from_every_route)
        .expect("thread")
        .join()
        .expect("decode");
}
