//! Relating selected blocks to their source file.
use super::{HashMap, V};

/// The path of every node of the file's own tree, by its place.
pub(super) fn file_places(text: &str, defaults: &crate::RenderOptions) -> HashMap<String, String> {
    let mut places = HashMap::new();
    if let Some(tree) = crate::tree_json_value(text, defaults) {
        let mut pending = vec![(&tree, String::new())];
        while let Some((value, path)) = pending.pop() {
            if let Some(key) = place_key(V::Json(value)) {
                places.entry(key).or_insert_with(|| path.clone());
            }
            let Some(object) = value.as_object() else {
                continue;
            };
            for (slot, child) in object {
                if slot == "pos" || slot == "attrs" {
                    continue;
                }
                if child["type"].is_string() {
                    pending.push((child, format!("{path}/{slot}")));
                } else if let Some(items) = child.as_array() {
                    for (index, item) in items.iter().enumerate() {
                        if item["type"].is_string() {
                            pending.push((item, format!("{path}/{slot}/{index}")));
                        }
                    }
                }
            }
        }
    }
    places
}

/// C2-N-087: a selected block keeps its place in the file, so its path in the file's own tree is found by that place.
pub(super) fn section_paths(node: V<'_>, places: &HashMap<String, String>) -> HashMap<String, String> {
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

fn place_key(node: V<'_>) -> Option<String> {
    let start = node.field("/pos/startOffset").as_u64()?;
    let end = node.field("/pos/endOffset").as_u64()?;
    // Section selection compares the claimed expansion with the core file.
    let kind = match node.at("source").at("form").as_str() {
        Some("div") => "div",
        Some("fence") => "code_block",
        _ => node.ty().as_str()?,
    };
    Some(format!("{kind}\0{start}\0{end}"))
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
