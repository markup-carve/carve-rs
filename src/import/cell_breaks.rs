//! The cell pass of HTML import: a soft break in a table cell becomes a space, and a `<br>` stays a hard break.

use super::alt::join_alt_lines;
use super::inline::{coalesce, ty};
use super::value::{Key, Value, obj};

/// C2-M-038: the hard breaks at the start of a cell are dropped. Those at its end go with the edge of the content (C2-M-019).
pub(super) fn drop_leading_breaks(children: &mut Vec<Value>) -> Vec<Value> {
    let leading = children
        .iter()
        .take_while(|child| ty(child) == "hard_break")
        .count();
    children.drain(..leading).collect()
}

/// C2-M-038: soft breaks in a cell become spaces, through every inline container; C2-M-015 joins the
/// text of each list a break was flattened in.
pub(super) fn flatten_soft_breaks(children: &mut Vec<Value>) -> bool {
    let mut changed = false;
    // Groups in carve-js order: each group front to back, nested groups last in, first out.
    let mut pending: Vec<&mut Vec<Value>> = vec![children];
    while let Some(group) = pending.pop() {
        if replace_soft_breaks(group) {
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

fn replace_soft_breaks(group: &mut [Value]) -> bool {
    let mut replaced = false;
    for child in group.iter_mut() {
        if ty(child) == "soft_break" {
            *child = obj! { "type" => "text", "value" => " " };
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
