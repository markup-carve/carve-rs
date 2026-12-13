//! Structured output of the standard tabs renderer.

use crate::api::{Attribute, Element, Error, Output, RenderContext};
use crate::ast::owned::{BlockExtension, Children, Node};
use crate::options::Mode;

fn slot<'a>(node: &'a BlockExtension, name: &str) -> &'a [Node] {
    node.slot(name).map_or(&[], Children::as_slice)
}

fn wrapper(node: &Node, cx: &RenderContext<'_>, aria: bool) -> Vec<Attribute> {
    let mut attrs = cx.attributes(node);
    let authored = node.attrs();
    let mut classes = vec!["tabs".to_string()];
    if let Some(authored) = authored {
        classes.extend(authored.classes.iter().cloned());
    }
    let class = Attribute::new("class", classes.join(" "));
    if let Some(attribute) = attrs.iter_mut().find(|attr| attr.name == "class") {
        *attribute = class;
    } else {
        let index = usize::from(attrs.first().is_some_and(|attr| attr.name == "id"));
        attrs.insert(index, class);
    }
    let authored_name = authored.is_some_and(|attrs| {
        attrs.get("aria-label").is_some() || attrs.get("aria-labelledby").is_some()
    });
    let role = if aria && cx.mode() != Mode::Static {
        "tablist"
    } else {
        "group"
    };
    let mut before_source = attrs
        .iter()
        .position(|attr| attr.name == "data-source-line")
        .unwrap_or(attrs.len());
    if authored.is_none_or(|attrs| attrs.get("role").is_none()) {
        attrs.insert(before_source, Attribute::new("role", role));
        before_source += 1;
    }
    if !authored_name {
        let label = cx.options().labels.tabs_group.as_str();
        if !label.is_empty() {
            attrs.insert(before_source, Attribute::new("aria-label", label));
        }
    }
    attrs
}

fn title(tab: &BlockExtension, at: usize, cx: &RenderContext<'_>) -> (String, Output) {
    let title = slot(tab, "title");
    if title.is_empty() {
        let label = format!("Tab {}", at + 1);
        (label.clone(), Output::text(label))
    } else {
        (cx.plain_text(title), cx.inlines(title))
    }
}

fn selected(tabs: &[Node]) -> usize {
    tabs.iter()
        .position(|tab| {
            tab.attrs()
                .is_some_and(|attrs| attrs.key_values.iter().any(|(key, _)| key == "selected"))
        })
        .unwrap_or(0)
}

fn static_tabs(tabs: &[Node], cx: &RenderContext<'_>) -> Vec<Output> {
    tabs.iter()
        .enumerate()
        .filter_map(|(at, tab)| {
            let Node::BlockExtension(tab) = tab else {
                return None;
            };
            let (_, title) = title(tab, at, cx);
            Some(
                Element::new("section")
                    .with_attribute("class", "tabs-panel")
                    .with_child(
                        Element::new("h3")
                            .with_attribute("class", "tabs-label")
                            .with_child(title),
                    )
                    .with_child(cx.blocks(slot(tab, "body")))
                    .into(),
            )
        })
        .collect()
}

fn css_controls(
    tabs: &[Node],
    selected: usize,
    group: &str,
    cx: &RenderContext<'_>,
) -> Vec<Output> {
    let mut controls = Vec::new();
    for (at, tab) in tabs.iter().enumerate() {
        let Node::BlockExtension(tab) = tab else {
            continue;
        };
        let (_, title) = title(tab, at, cx);
        let id = format!("{group}-{at}");
        let mut input = Element::new("input")
            .with_attribute("type", "radio")
            .with_attribute("name", cx.attribute("id", group, None))
            .with_attribute("id", &id);
        if at == selected {
            input = input.with_flag("checked");
        }
        controls.push(input.into());
        controls.push(
            Element::new("label")
                .with_attribute("for", id)
                .with_child(title)
                .into(),
        );
    }
    controls
}

fn css_panels(tabs: &[Node], cx: &RenderContext<'_>) -> Vec<Output> {
    tabs.iter()
        .enumerate()
        .filter_map(|(at, tab)| {
            let Node::BlockExtension(tab) = tab else {
                return None;
            };
            let (label, _) = title(tab, at, cx);
            Some(
                Element::new("div")
                    .with_attribute("class", "tab-panel")
                    .with_attribute("role", "group")
                    .with_attribute("aria-label", label)
                    .with_child(cx.blocks(slot(tab, "body")))
                    .into(),
            )
        })
        .collect()
}

fn aria_controls(
    tabs: &[Node],
    selected: usize,
    group: &str,
    cx: &RenderContext<'_>,
) -> Vec<Output> {
    tabs.iter()
        .enumerate()
        .filter_map(|(at, tab)| {
            let Node::BlockExtension(tab) = tab else {
                return None;
            };
            let (_, title) = title(tab, at, cx);
            let id = format!("{group}-{at}");
            let mut button = Element::new("button")
                .with_attribute("type", "button")
                .with_attribute("role", "tab")
                .with_attribute("id", &id)
                .with_attribute("aria-selected", (at == selected).to_string())
                .with_attribute("aria-controls", format!("{id}-panel"));
            if at != selected {
                button = button.with_attribute("tabindex", "-1");
            }
            Some(button.with_child(title).into())
        })
        .collect()
}

fn aria_panels(tabs: &[Node], selected: usize, group: &str, cx: &RenderContext<'_>) -> Vec<Output> {
    tabs.iter()
        .enumerate()
        .filter_map(|(at, tab)| {
            let Node::BlockExtension(tab) = tab else {
                return None;
            };
            let id = format!("{group}-{at}");
            let mut panel = Element::new("div")
                .with_attribute("class", "tab-panel")
                .with_attribute("role", "tabpanel")
                .with_attribute("id", format!("{id}-panel"))
                .with_attribute("aria-labelledby", id);
            if at != selected {
                panel = panel.with_flag("hidden");
            }
            Some(panel.with_child(cx.blocks(slot(tab, "body"))).into())
        })
        .collect()
}

pub(crate) fn render(
    node: &Node,
    cx: &RenderContext<'_>,
    group: &dyn Fn() -> String,
    aria: bool,
) -> Result<Output, Error> {
    let Node::BlockExtension(extension) = node else {
        return Err(Error::option("renderer", "tabs need a block extension"));
    };
    let tabs = slot(extension, "tabs");
    let children = if cx.mode() == Mode::Static {
        static_tabs(tabs, cx)
    } else {
        let selected = selected(tabs);
        let group = group();
        let mut children = if aria {
            aria_controls(tabs, selected, &group, cx)
        } else {
            css_controls(tabs, selected, &group, cx)
        };
        children.extend(if aria {
            aria_panels(tabs, selected, &group, cx)
        } else {
            css_panels(tabs, cx)
        });
        children
    };
    Ok(Element::new("div")
        .with_attributes(wrapper(node, cx, aria))
        .with_children(children)
        .into())
}
