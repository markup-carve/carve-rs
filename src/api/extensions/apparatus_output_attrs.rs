//! Standard renderer classes and authored attributes in core writer order.

use crate::api::{Attribute, RenderContext};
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
    attributes.retain(|attribute| attribute.name != "class");
    let mut classes: Vec<&str> = base.to_vec();
    if let Some(authored) = node.attrs() {
        for class in &authored.classes {
            if !classes.contains(&class.as_str()) {
                classes.push(class);
            }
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
