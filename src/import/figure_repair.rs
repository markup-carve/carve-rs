//! C2-M-118, C2-B-127: a figure group nested in another one reads as a div.
use super::dom::Id;
use super::value::{Map, Value};
use super::{Code, Cx};

/// The `<figure>` of a figure group, set by the reader and removed by the repair walk.
pub(crate) const FIGURE_ORIGIN: &str = "\u{0}figure";

/// C2-M-118: every `figure_group` anywhere inside another one becomes the div of
/// C2-B-127, reported at its figure. One pre-order walk, so the reports follow the
/// source and a deep nesting costs linear time. It also strips every origin mark.
pub(crate) fn repair_nested_groups(cx: &mut Cx, nodes: &mut [Value]) {
    let mut repaired: Vec<Id> = Vec::new();
    let mut stack: Vec<(&mut Value, bool)> = nodes.iter_mut().rev().map(|v| (v, false)).collect();
    while let Some((value, inside)) = stack.pop() {
        match value {
            Value::Array(items) => stack.extend(items.iter_mut().rev().map(|v| (v, inside))),
            Value::Object(m) => {
                let origin = m.remove(FIGURE_ORIGIN);
                let group = m.get("type").and_then(Value::as_str) == Some("figure_group");
                if group && inside {
                    if let Some(id) = origin.as_ref().and_then(Value::as_u64) {
                        repaired.extend(usize::try_from(id).ok());
                    }
                    nested_group_div(m);
                }
                push_fields(m, inside || group, &mut stack);
            }
            _ => {}
        }
    }
    for id in repaired {
        cx.report(
            id,
            Code::StructureRepaired,
            "A figure group inside a figure group read as a div",
        );
    }
}

/// The fields of a node in the order carve-js builds them: a caption after the body.
fn push_fields<'a>(m: &'a mut Map, inside: bool, stack: &mut Vec<(&'a mut Value, bool)>) {
    let mut caption = None;
    let mut fields = Vec::new();
    for (key, value) in m.iter_mut() {
        if key == "caption" {
            caption = Some(value);
        } else if matches!(value, Value::Array(_) | Value::Object(_)) {
            fields.push(value);
        }
    }
    stack.extend(caption.map(|c| (c, inside)));
    stack.extend(fields.into_iter().rev().map(|v| (v, inside)));
}

/// C2-B-127: class `figure` before the group's classes, its other attributes, its
/// children and then its caption's blocks.
fn nested_group_div(m: &mut Map) {
    m.insert("type".into(), "div".into());
    let caption = m.remove("caption");
    let mut children = match m.remove("children") {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    };
    if let Some(Value::Array(blocks)) =
        caption.and_then(|mut c| c.get_mut("children").map(Value::take))
    {
        children.extend(blocks);
    }
    m.insert("children".into(), Value::Array(children));
    if let Some(Value::Object(a)) =
        m.entry_or_insert_with("attrs".into(), || Value::Object(Map::new()))
    {
        let mut classes = vec![Value::from("figure")];
        if let Some(Value::Array(old)) = a.remove("classes") {
            classes.extend(old);
        }
        a.insert("classes".into(), Value::Array(classes));
    }
}
