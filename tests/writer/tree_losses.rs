//! Writes supplied trees and checks the source and every loss.
use carve::api::{Carve, Entry, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

pub(crate) const FIELD: &str = "field-unspellable";
pub(crate) const NODE: &str = "structure-unspellable";

pub(crate) fn text(value: &str) -> Value {
    json!({"type": "text", "value": value})
}

pub(crate) fn soft() -> Value {
    json!({"type": "soft_break"})
}

pub(crate) fn hard() -> Value {
    json!({"type": "hard_break"})
}

pub(crate) fn comment(form: &str, value: &str) -> Value {
    json!({"type": "comment", "form": form, "value": value})
}

pub(crate) fn block(kind: &str, children: &Value) -> Value {
    json!({"type": kind, "children": children})
}

/// An extension with no source form, which is written as its fallback.
pub(crate) fn extension(children: &Value, fallback: &Value) -> Value {
    json!({"type": "inline_extension", "name": "x.y", "version": "1", "props": {"k": "v"},
        "children": children, "fallback": fallback})
}

/// A pipe table of one row.
pub(crate) fn row(cells: &[Value]) -> Value {
    let columns: Vec<_> = cells
        .iter()
        .map(|_| json!({"type": "table_column"}))
        .collect();
    let cells: Vec<_> = cells
        .iter()
        .map(|content| {
            json!({"type": "table_cell", "header": false, "children": [block("cell_paragraph", content)]})
        })
        .collect();
    let body = block("table_body", &json!([block("table_row", &json!(cells))]));
    json!({"type": "table", "columns": columns, "children": [body]})
}

/// Writes the document `blocks`. The paths of `losses` leave out each `children` step. C2-W-167: where no
/// `x.y` has a source form, the list that declares it is lost in front of them.
pub(crate) fn check(blocks: &[Value], source: &str, losses: &[(&str, &str)]) -> Result<(), Error> {
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "x.y", "version": "1", "required": false, "slots": []}],
        "children": blocks});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let is_unused = !json!(blocks).to_string().contains("\"source\":{");
    let found = if is_unused {
        written.diagnostics.iter().collect()
    } else {
        beside_the_list(&written.diagnostics)
    };
    let found: Vec<_> = found
        .into_iter()
        .map(|loss| {
            let path = loss.path.clone().unwrap_or_default();
            (loss.code.to_string(), path.replace("/children/", "/"))
        })
        .collect();
    let wanted: Vec<_> = is_unused
        .then_some(&(FIELD, "/extensions"))
        .into_iter()
        .chain(losses)
        .map(|(code, path)| ((*code).to_string(), (*path).to_string()))
        .collect();
    assert_eq!(
        (written.source.as_str(), found),
        (source, wanted),
        "{blocks:?}"
    );
    Ok(())
}

/// The losses without the one of the extension list, for trees that declare more than they use (C2-W-167).
/// `writer_extension_list_8935` checks the list.
pub(crate) fn beside_the_list(losses: &[Entry]) -> Vec<&Entry> {
    let list = |loss: &&Entry| loss.path.as_deref() != Some("/extensions");
    losses.iter().filter(list).collect()
}
