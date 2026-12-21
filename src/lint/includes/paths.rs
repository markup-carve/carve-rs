//! Relating selected blocks to their source file.
use super::{HashMap, V};
use crate::ast::{ExtensionForm, NodeKind};
use crate::parse_paths::Slot;

#[derive(Eq, Hash, PartialEq)]
pub(super) struct Place {
    kind: NodeKind,
    start: u64,
    end: u64,
}

/// Index section targets in the same claimed file view as their findings.
pub(super) fn file_places(tree: V<'_>) -> HashMap<Place, String> {
    let mut places = HashMap::new();
    visit_places(tree, |key, path| {
        places.entry(key).or_insert(path);
    });
    places
}

/// A selected block can change form outside its original parent. Map
/// descendant positions too, down to the deepest surviving owner (C2-N-087).
pub(super) fn section_paths(
    node: V<'_>,
    places: &HashMap<Place, String>,
) -> HashMap<String, String> {
    let mut paths = HashMap::new();
    visit_places(node, |key, path| {
        if let Some(original) = places.get(&key) {
            paths.insert(original.clone(), path);
        }
    });
    paths
}

fn visit_places(tree: V<'_>, mut visit: impl FnMut(Place, String)) {
    let mut pending = vec![(tree, String::new())];
    while let Some((node, path)) = pending.pop() {
        if !path.is_empty() {
            if let Some(key) = place_key(node) {
                visit(key, path.clone());
            }
            // Descendants of a nested include have positions in another file.
            if matches!(node, V::Node(crate::ast::Node::Include(_))) {
                continue;
            }
        }
        let slots = node.at("slots");
        let (slot, body) = match slots.get(Slot::Panels.name()) {
            Some(panels) => (Some(Slot::Panels), panels),
            None => super::include_body(node),
        };
        for (field, list, core) in [
            (slot, body, "children"),
            (Some(Slot::Title), slots.at(Slot::Title.name()), "title"),
            (None, node.at("title"), "title"),
        ] {
            let Some(children) = list.as_array() else {
                continue;
            };
            let name = match field {
                Some(slot) => format!("slots/{}", slot.name()),
                None => core.to_owned(),
            };
            for (index, child) in children.iter().enumerate() {
                pending.push((child, format!("{path}/{name}/{index}")));
            }
        }
    }
}

fn place_key(node: V<'_>) -> Option<Place> {
    let start = node.field("/pos/startOffset").as_u64()?;
    let end = node.field("/pos/endOffset").as_u64()?;
    // An enclosing claim can change whether a selected div is claimed again.
    let form = node
        .at("source")
        .at("form")
        .as_str()
        .and_then(ExtensionForm::from_name);
    let kind = match form {
        Some(ExtensionForm::Div) => NodeKind::Div,
        Some(ExtensionForm::Fence) => NodeKind::CodeBlock,
        _ => NodeKind::from_name(node.ty().as_str()?),
    };
    Some(Place { kind, start, end })
}

/// The path under the include of a finding at `path` in the file's own tree, by the longest selected block around it.
pub(super) fn path_under(paths: &HashMap<String, String>, path: &str) -> Option<String> {
    let mut end = path.len();
    while end > 0 {
        if let Some(under) = paths.get(&path[..end]) {
            return Some(format!("{under}{}", &path[end..]));
        }
        end = path[..end].rfind('/').unwrap_or(0);
    }
    None
}
