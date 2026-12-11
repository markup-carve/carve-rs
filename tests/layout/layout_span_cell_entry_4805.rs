//! carve-rs#4805: a fragment that joins a cell through a span mark is a piece of that cell's entry.

use carve::api;
use carve::options::ParseOptions;
use serde_json::{Value, json};

const CELL: &str = "/children/0/children/0/children/0/children/0";
const TEXT: &str = "/children/0/children/0/children/0/children/0/children/0/children/0";

fn entries(src: &str) -> Vec<Value> {
    let parsed = api::parse_with_layout(src, &ParseOptions::default()).unwrap();
    parsed.layout.as_value()["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n.get("wraps").is_some() || n.get("continuationLines").is_some())
        .cloned()
        .collect()
}

#[test]
fn a_colspan_cell_takes_the_fragment_under_its_mark() {
    assert_eq!(
        entries("| a | < |\n+ b | c |\n"),
        vec![
            json!({"path":"/children/0/children/0/children/0","startOffset":0,"endOffset":19,"continuationLines":1}),
            json!({"path":CELL,"startOffset":1,"endOffset":18,"wraps":[
                {"line":1,"path":TEXT,"offset":2,"col":0},
                {"line":1,"path":TEXT,"offset":4,"col":1},
            ]}),
        ]
    );
}

#[test]
fn the_wraps_of_a_colspan_cell_sort_by_line() {
    let nodes = entries("| a | < |\n+ b | c |\n+ d | e |\n");
    assert_eq!(
        nodes[1],
        json!({"path":CELL,"startOffset":1,"endOffset":28,"wraps":[
            {"line":1,"path":TEXT,"offset":2,"col":0},
            {"line":1,"path":TEXT,"offset":6,"col":1},
            {"line":2,"path":TEXT,"offset":4,"col":0},
            {"line":2,"path":TEXT,"offset":8,"col":1},
        ]})
    );
}

#[test]
fn a_rowspan_cell_names_the_row_of_its_fragment() {
    let nodes = entries("| a | x |\n| ^ | y |\n+ b | c |\n");
    assert_eq!(
        nodes[0],
        json!({"path":CELL,"startOffset":1,"endOffset":24,"wraps":[
            {"line":1,"path":TEXT,"offset":2,"row":1},
        ]})
    );
}
