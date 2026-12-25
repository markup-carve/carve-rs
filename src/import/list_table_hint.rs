//! C2-M-112: the first flattened cell of each outermost table names the option that keeps its blocks.

use super::list_table::holds_blocks;
use super::value::Value;
use crate::api::Entry;
use std::collections::{HashMap, HashSet};

/// The same text in carve-js and carve-php.
const HINT: &str = "The blocks in the cells of this table were flattened; the import option listTable (--list-table) keeps them";

/// The pointer steps from a table to a cell: group, row and cell, each `children/N`.
const CELL_STEPS: usize = 6;

fn holds_lost_blocks(node: &Value) -> bool {
    node["type"].as_str() == Some("table_cell") && holds_blocks(node)
}

/// The path of the outermost table whose blocks the option keeps, for the `path` of a cell of
/// blocks; a caption holds no list table.
fn outermost_table(tree: &Value, path: &str) -> Option<String> {
    if path.contains("/caption/") {
        return None;
    }
    let steps: Vec<&str> = path.split('/').collect();
    let mut node = tree;
    let mut table = None;
    for (at, step) in steps.iter().enumerate().skip(1) {
        node = match step.parse::<usize>() {
            Ok(index) => node.as_array()?.get(index)?,
            Err(_) => node.get(step)?,
        };
        if table.is_none() && holds_lost_blocks(node) {
            table = steps.get(..(at + 1).checked_sub(CELL_STEPS)?);
        }
    }
    table
        .filter(|_| holds_lost_blocks(node))
        .map(|steps| steps.join("/"))
}

/// The child indexes of a path that holds `children` steps only: its place in the document.
fn position(path: &str) -> Vec<usize> {
    path.split('/')
        .filter_map(|step| step.parse().ok())
        .collect()
}

/// The paths of the cells whose loss carries the hint: the first of each outermost table.
pub(crate) fn hinted_cells(tree: &Value, losses: &[Entry]) -> HashSet<String> {
    let mut first: HashMap<String, (Vec<usize>, &str)> = HashMap::new();
    for path in losses
        .iter()
        .filter(|entry| entry.code == "structure-unspellable")
        .filter_map(|entry| entry.path.as_deref())
    {
        let Some(table) = outermost_table(tree, path) else {
            continue;
        };
        // The writer reports a cell with a row span before the cells to its left.
        let cell = (position(path), path);
        first
            .entry(table)
            .and_modify(|known| {
                if cell < *known {
                    known.clone_from(&cell);
                }
            })
            .or_insert(cell);
    }
    first
        .into_values()
        .map(|(_, path)| path.to_owned())
        .collect()
}

/// Gives the losses of the `cells` their message; a repair of the source may have replaced the entries.
pub(crate) fn name_option(cells: &HashSet<String>, losses: &mut [Entry]) {
    if cells.is_empty() {
        return;
    }
    for entry in losses {
        let hinted = entry.path.as_ref().is_some_and(|path| cells.contains(path));
        if hinted && entry.code == "structure-unspellable" {
            HINT.clone_into(&mut entry.message);
        }
    }
}
