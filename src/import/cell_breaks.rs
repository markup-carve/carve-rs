//! The cell pass of HTML import: line breaks in a table cell become spaces.

use super::alt::join_alt_lines;
use super::inline::{coalesce, ty};
use super::value::{Key, Value, obj};

/// C2-M-038: breaks in a cell become spaces, through every inline container; C2-M-015 joins the
/// text of each list a break was flattened in.
pub(super) fn flatten_breaks(children: &mut Vec<Value>, dropped: &mut Vec<Value>) -> bool {
    let mut changed = false;
    // Groups in carve-js order: each group front to back, nested groups last in, first out.
    let mut pending: Vec<&mut Vec<Value>> = vec![children];
    while let Some(group) = pending.pop() {
        if replace_breaks(group, dropped) {
            *group = coalesce(std::mem::take(group));
            changed = true;
        }
        for child in group.iter_mut() {
            match ty(child) {
                "ruby" => push_ruby_parts(child, &mut pending),
                "citation_group" => {}
                "image" => changed |= join_alt_lines(child),
                _ => {
                    if let Some(list) = child.get_mut("children").and_then(Value::as_array_mut) {
                        pending.push(list);
                    }
                }
            }
        }
    }
    changed
}

fn replace_breaks(group: &mut [Value], dropped: &mut Vec<Value>) -> bool {
    let mut replaced = false;
    for child in group.iter_mut() {
        if matches!(ty(child), "soft_break" | "hard_break") {
            let text = obj! { "type" => "text", "value" => " " };
            dropped.push(std::mem::replace(child, text));
            replaced = true;
        }
    }
    replaced
}

fn push_ruby_parts<'a>(ruby: &'a mut Value, pending: &mut Vec<&'a mut Vec<Value>>) {
    for pair in ruby
        .get_mut("pairs")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        // carve-js pushes `base`, then `annotation`; the sorted keys come the other way.
        if let Some(m) = pair.as_object_mut() {
            let mut parts: Vec<(&Key, &mut Value)> = m
                .iter_mut()
                .filter(|(k, _)| k.as_str() == "base" || k.as_str() == "annotation")
                .collect();
            parts.reverse();
            for (_, v) in parts {
                pending.extend(v.as_array_mut());
            }
        }
    }
}
