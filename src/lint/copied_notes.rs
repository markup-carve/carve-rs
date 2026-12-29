//! Note uses inside snippet copies, which the source-based lint model cannot see.

use super::{Diagnostic, V};
use std::collections::HashSet;

/// A copy has no position, so the source-based lint model cannot see its use of a note.
/// Read the resolved copy graph of the tree lint already parsed, without calling a resolver again.
pub(super) fn uses<'a>(doc: &'a crate::ast::Document<'a>) -> HashSet<(Option<String>, u32)> {
    let mut pending = vec![V::Doc(doc)];
    let mut has_use = false;
    while let Some(node) = pending.pop() {
        if node.ty().as_str() == Some("snippet_use") {
            has_use = true;
            break;
        }
        node.each(&mut |_, child| {
            if let Some(items) = child.as_array() {
                pending.extend(items);
            } else if child.is_container() {
                pending.push(child);
            }
        });
    }
    if !has_use {
        return HashSet::new();
    }
    let arena = crate::Arena::new();
    let owned = doc.owned_deep_without_files();
    let mut copy = owned.in_arena_deep(&arena);
    let mut diagnostics = Vec::new();
    let _guard = crate::expand_tree(
        &mut copy,
        &crate::RenderOptions::default(),
        &arena,
        &mut diagnostics,
    );
    let files = crate::resolve_tree_unflattened(&mut copy, &crate::RenderOptions::default(), &arena);
    let order = crate::resolve::order::Order::build_with(&copy, files.as_ref());
    order
        .notes
        .iter()
        .filter(|note| !note.refs.is_empty())
        .filter_map(|note| {
            let pos = note.node.pos()?;
            Some((
                files
                    .as_ref()
                    .and_then(|files| files.file_of_pos(pos))
                    .map(str::to_string),
                pos.start_offset,
            ))
        })
        .collect()
}

pub(super) fn retain_used(out: &mut Vec<Diagnostic>, used: &HashSet<(Option<String>, u32)>) {
    out.retain(|d| {
        d.code != "unused-footnote-definition"
            || !d
                .pos
                .is_some_and(|pos| used.contains(&(d.file.clone(), pos.start_offset)))
    });
}
