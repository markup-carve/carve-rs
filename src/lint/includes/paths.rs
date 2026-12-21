//! Relating selected blocks to their source file.
use super::{HashMap, V};
use crate::ast::{ExtensionForm, NodeKind};

#[derive(Eq, Hash, PartialEq)]
pub(super) struct Place {
    kind: NodeKind,
    start: u64,
    end: u64,
}

/// Index section targets in the same claimed file view as their findings.
pub(super) fn file_places(tree: V<'_>) -> HashMap<Place, String> {
    let mut places = HashMap::new();
    let mut pending = vec![(tree, String::new())];
    while let Some((node, path)) = pending.pop() {
        if let Some(key) = place_key(node) {
            places.entry(key).or_insert_with(|| path.clone());
        }
        let (slot, body) = super::include_body(node);
        let Some(children) = body.as_array() else {
            continue;
        };
        for (index, child) in children.iter().enumerate() {
            let child_path = match slot {
                Some(slot) => format!("{path}/slots/{}/{index}", slot.name()),
                None => format!("{path}/children/{index}"),
            };
            pending.push((child, child_path));
        }
    }
    places
}

/// C2-N-087: a selected block keeps its place in the file, so its path in the file's own tree is found by that place.
pub(super) fn section_paths(
    node: V<'_>,
    places: &HashMap<Place, String>,
) -> HashMap<String, String> {
    let mut paths = HashMap::new();
    let children = node.at("children").as_array();
    for (index, child) in children
        .into_iter()
        .flat_map(|children| (0..children.len()).filter_map(move |index| children.get(index)))
        .enumerate()
    {
        if let Some(path) = place_key(child).and_then(|key| places.get(&key)) {
            paths.insert(path.clone(), format!("/children/{index}"));
        }
    }
    paths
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
