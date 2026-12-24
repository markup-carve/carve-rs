//! Structured output of generated and placed tables of contents.

use super::TocRenderer;
use crate::api::extension::places::{PlaceRenderer, Places, slot};
use crate::api::{Attribute, Element, Error, Output, RenderContext};
use crate::ast;
use crate::ast::owned::{BlockExtension, Node};
use crate::html::NodeOrigin;

fn nav_name(node: &Node, cx: &RenderContext<'_>) -> Vec<Attribute> {
    let authored = node.attrs().is_some_and(|attrs| {
        attrs.get("aria-label").is_some() || attrs.get("aria-labelledby").is_some()
    });
    let label = cx.label("tocNav").unwrap_or("Table of contents");
    if authored || label.is_empty() {
        Vec::new()
    } else {
        vec![Attribute::new("aria-label", label)]
    }
}

fn props_string<'a>(node: &'a BlockExtension, key: &str) -> Option<&'a str> {
    node.props.as_ref()?.get(key)?.as_str()
}

fn props_true(node: &BlockExtension, key: &str) -> bool {
    node.props
        .as_ref()
        .and_then(|props| props.get(key))
        .is_some_and(|value| value.as_bool() == Some(true))
}

/// A placed or generated contents list: the node in the tree and its shell.
struct Toc<'s, 'n, 'a> {
    tree: &'n ast::Node<'a>,
    places: &'s Places<'n, 'a>,
    node: &'s Node,
    extension: &'s BlockExtension,
}

fn plain_toc(toc: &Toc<'_, '_, '_>, cx: &RenderContext<'_>) -> Output {
    let (node, extension) = (toc.node, toc.extension);
    let depth = cx.block_depth();
    let close = format!("\n{}", "  ".repeat(depth));
    let mut attrs = cx.attributes(node);
    let list = slot(toc.tree, "list").unwrap_or_default();
    let list = toc.places.blocks(list, Some(depth + 1));
    if props_true(extension, "collapsible") {
        if props_true(extension, "open") {
            if let Some(authored) = attrs
                .iter_mut()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("open"))
            {
                *authored = Attribute::flag("open");
            } else {
                let before_source = attrs
                    .iter()
                    .position(|attribute| attribute.name == "data-source-line")
                    .unwrap_or(attrs.len());
                attrs.insert(before_source, Attribute::flag("open"));
            }
        }
        let summary = props_string(extension, "summary").unwrap_or("Table of Contents");
        return Element::new("details")
            .with_attributes(attrs)
            .with_child(Output::text(format!("\n{}", "  ".repeat(depth + 1))))
            .with_child(Element::new("summary").with_child(Output::text(summary)))
            .with_child(Output::text("\n"))
            .with_child(list)
            .with_child(Output::text(close))
            .into();
    }
    attrs.extend(nav_name(node, cx));
    Element::new("nav")
        .with_attributes(attrs)
        .with_child(Output::text("\n"))
        .with_child(list)
        .with_child(Output::text(close))
        .into()
}

fn placement_head(toc: &Toc<'_, '_, '_>, cx: &RenderContext<'_>) -> (Vec<Output>, Vec<Attribute>) {
    let (node, extension) = (toc.node, toc.extension);
    let mut head = Vec::new();
    let mut name = nav_name(node, cx);
    let title = slot(toc.tree, "title").unwrap_or_default();
    if !title.is_empty() {
        let id = if name.is_empty() {
            String::new()
        } else {
            cx.next_group_id("toc-title", &[String::new()])
        };
        if !id.is_empty() {
            name = vec![Attribute::new("aria-labelledby", &id)];
        }
        let mut paragraph = Element::new("p").with_attribute("class", "admonition-title");
        if !id.is_empty() {
            paragraph = paragraph.with_attribute("id", id);
        }
        head.push(paragraph.with_child(toc.places.inlines(title)).into());
    }
    if let Some(label) = props_string(extension, "label").filter(|label| !label.is_empty()) {
        head.push(
            Element::new("p")
                .with_attribute("class", "div-label")
                .with_child(Output::text(label))
                .into(),
        );
    }
    (head, name)
}

fn placed_toc(toc: &Toc<'_, '_, '_>, cx: &RenderContext<'_>) -> Output {
    let depth = cx.block_depth();
    let inner = "  ".repeat(depth + 1);
    let close = "  ".repeat(depth);
    let (head, name) = placement_head(toc, cx);
    let mut children = Vec::new();
    for line in head {
        children.push(Output::text(format!("\n{inner}")));
        children.push(line);
    }
    let list = slot(toc.tree, "list").unwrap_or_default();
    if !list.is_empty() {
        children.push(Output::text("\n"));
        children.push(toc.places.blocks(list, Some(depth + 1)));
    }
    if !children.is_empty() {
        children.push(Output::text(format!("\n{close}")));
    }
    let mut attrs = cx.attributes(toc.node);
    attrs.extend(name);
    let nav: Output = Element::new("nav")
        .with_attributes(attrs)
        .with_children(children)
        .into();
    let body = slot(toc.tree, "body").unwrap_or_default();
    if body.is_empty() {
        nav
    } else {
        Output::fragment([
            toc.places.blocks(body, Some(depth)),
            Output::text(format!("\n{close}")),
            nav,
        ])
    }
}

impl PlaceRenderer for TocRenderer {
    fn render<'n, 'a>(
        &self,
        node: &'n ast::Node<'a>,
        origin: &NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let shell = origin.shell(node);
        let Node::BlockExtension(extension) = &shell else {
            return Err(Error::option("renderer", "toc needs a block extension"));
        };
        let toc = Toc {
            tree: node,
            places,
            node: &shell,
            extension,
        };
        Ok(if self.placed {
            placed_toc(&toc, cx)
        } else {
            plain_toc(&toc, cx)
        })
    }
}
