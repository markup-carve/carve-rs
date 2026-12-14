//! Standard renderer classes and authored attributes in core writer order.

use crate::api::{Attribute, AttributeValue, RenderContext};
use crate::ast::owned::Node;

pub(crate) fn output_attrs(
    node: &Node,
    cx: &RenderContext<'_>,
    base: &[&str],
    drop: &[&str],
) -> Vec<Attribute> {
    let mut attributes = cx.attributes(node);
    attributes.retain(|attribute| {
        !drop
            .iter()
            .any(|name| attribute.name.eq_ignore_ascii_case(name))
    });
    if base.is_empty() {
        return attributes;
    }
    let filtered_classes = attributes
        .iter()
        .find_map(|attribute| match attribute {
            Attribute {
                name,
                value: AttributeValue::Text(value),
                ..
            } if name == "class" => Some(value.clone()),
            _ => None,
        })
        .unwrap_or_default();
    attributes.retain(|attribute| attribute.name != "class");
    let mut classes: Vec<&str> = base.to_vec();
    for class in filtered_classes.split_whitespace() {
        if !classes.contains(&class) {
            classes.push(class);
        }
    }
    let index = usize::from(
        attributes
            .first()
            .is_some_and(|attribute| attribute.name == "id"),
    );
    attributes.insert(index, Attribute::new("class", classes.join(" ")));
    attributes
}
