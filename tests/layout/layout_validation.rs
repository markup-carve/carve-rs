//! A writer refuses a malformed sidecar before it writes (C2-W-001, C2-L-058).

use carve::ParseOptions;
use carve::api::{self, Carve, SourceLayout, WriteOptions};
use serde_json::{Value, json};

fn write(source: &str, layout: Value) -> Result<String, api::Error> {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let mut opts = WriteOptions::default();
    opts.layout = Some(SourceLayout::from(layout));
    Carve::new().write(&tree, &opts)
}

#[test]
fn accepts_minimal_records_and_invalid_utf8_bytes() {
    let minimal = json!({"version":2,"encoding":"utf-8","source":"a","lineEndings":"none","bom":false,
        "nodes":[{"path":"/children/0","startOffset":0,"endOffset":1}]});
    assert_eq!(write("a", minimal).unwrap(), "a\n");
    let bytes = json!({"version":2,"encoding":"base64","source":"Yf9i","lineEndings":"none","bom":false,
        "nodes":[{"path":"/children/0","startOffset":0,"endOffset":3}]});
    write("a\u{fffd}b", bytes).unwrap();
}

#[test]
fn rejects_duplicate_paths_unpaired_fences_and_unknown_facts() {
    let base = json!({"version":2,"encoding":"utf-8","source":"a","lineEndings":"none","bom":false,
        "nodes":[{"path":"/children/0","startOffset":0,"endOffset":1}]});
    let mut cases: Vec<(&str, Value, &str, &str)> = Vec::new();
    let mut duplicate = base.clone();
    let first = duplicate["nodes"][0].clone();
    duplicate["nodes"].as_array_mut().unwrap().push(first);
    cases.push(("a", duplicate, "/nodes/1/path", "entry-order"));
    // C2-L-027 is judged only where the node type defines openerRaw (C2-L-058).
    let fence = json!({"version":2,"encoding":"utf-8","source":"```\nx\n```\n","lineEndings":"lf",
        "bom":false,"nodes":[{"path":"/children/0","startOffset":0,"endOffset":9,"openerRaw":"```"}]});
    cases.push(("```\nx\n```\n", fence, "/nodes/0", "unpaired-raw"));
    let mut unknown = base;
    unknown["nodes"][0]["leadingPipe"] = true.into();
    cases.push(("a", unknown, "/nodes/0/leadingPipe", "invalid-record"));
    for (source, layout, path, reason) in cases {
        let error = write(source, layout).unwrap_err();
        assert_eq!(error.spec_name(), "CarveLayoutError");
        assert_eq!(error.path(), Some(path));
        assert_eq!(error.reason(), Some(reason));
    }
}

#[test]
fn ignores_facts_the_node_type_does_not_define() {
    let record = |nodes: Value| json!({"version":2,"encoding":"utf-8","source":"a","lineEndings":"none","bom":false,"nodes":nodes});
    let unpaired_on_paragraph =
        record(json!([{"path":"/children/0","startOffset":0,"endOffset":1,"openerRaw":"```"}]));
    assert_eq!(write("a", unpaired_on_paragraph).unwrap(), "a\n");
    let wraps_past_cell_on_paragraph =
        record(json!([{"path":"/children/0","startOffset":0,"endOffset":1,
        "wraps":[{"line":1,"path":"/children/0/children/0","offset":9}]}]));
    assert_eq!(write("a", wraps_past_cell_on_paragraph).unwrap(), "a\n");
    // The schema still holds on an entry that names no node.
    let bad_type_on_missing_node =
        record(json!([{"path":"/children/4","startOffset":0,"endOffset":1,"fenced":"yes"}]));
    let error = write("a", bad_type_on_missing_node).unwrap_err();
    assert_eq!(error.path(), Some("/nodes/0/fenced"));
}
