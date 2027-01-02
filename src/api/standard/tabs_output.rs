//! Structured output of the standard tabs renderer.

use crate::api::extension::places::{Places, slot};
use crate::api::{Attribute, AttributeValue, Element, Error, Output, RenderContext};
use crate::ast::{Node, owned};
use crate::html::NodeOrigin;
use crate::options::Mode;

fn wrapper(node: &owned::Node, cx: &RenderContext<'_>, aria: bool) -> Vec<Attribute> {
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

fn has(attrs: &[Attribute], name: &str) -> bool {
    attrs.iter().any(|a| a.name.eq_ignore_ascii_case(name))
}

/// The authored attributes of a tab on its panel, with the generated class first and without
/// `selected`, which only chooses the tab (C2-X-056).
fn panel(tab: &Node<'_>, name: &str, cx: &RenderContext<'_>) -> Vec<Attribute> {
    let mut attrs = cx.authored_attributes(tab);
    attrs.retain(|a| !a.name.eq_ignore_ascii_case("selected"));
    let mut classes = vec![name];
    let own = tab.attrs().map(|a| a.owned().classes).unwrap_or_default();
    for class in own.iter().map(String::as_str) {
        if !crate::html::url::value_fails(class) && !classes.contains(&class) {
            classes.push(class);
        }
    }
    let class = Attribute::new("class", classes.join(" "));
    attrs.retain(|a| a.name != "class");
    let at = usize::from(attrs.first().is_some_and(|a| a.name == "id"));
    attrs.insert(at, class);
    attrs
}

/// C2-X-047: the generated role and name that no authored attribute replaces.
fn unauthored(attrs: &[Attribute], role: &str, key: &str, name: &str) -> [Option<Attribute>; 2] {
    let named = has(attrs, "aria-label") || has(attrs, "aria-labelledby");
    [
        (!has(attrs, "role")).then(|| Attribute::new("role", role)),
        (!named).then(|| Attribute::new(key, name)),
    ]
}

/// The id of the ARIA panel of a button: the authored one that `aria-controls` can name, else the
/// generated one.
fn panel_id(tab: &Node<'_>, button: &str) -> String {
    match tab.attrs().and_then(|a| a.owned().id) {
        Some(id) if !id.is_empty() && !id.contains(['\t', '\n', '\x0c', '\r', ' ']) => id,
        _ => format!("{button}-panel"),
    }
}

/// The attributes of an ARIA panel: the generated ones keep their order.
fn aria_panel(
    tab: &Node<'_>,
    button: &str,
    hidden: bool,
    cx: &RenderContext<'_>,
) -> Vec<Attribute> {
    let mut rest = panel(tab, "tab-panel", cx);
    rest.retain(|a| a.name != "id");
    let [role, name] = unauthored(&rest, "tabpanel", "aria-labelledby", button);
    let mut attrs = vec![rest.remove(0)];
    attrs.extend(role);
    attrs.push(Attribute::new("id", panel_id(tab, button)));
    attrs.extend(name);
    if hidden && !has(&rest, "hidden") {
        rest.push(Attribute {
            name: "hidden".to_string(),
            value: AttributeValue::Present,
        });
    }
    attrs.extend(rest);
    attrs
}

/// The language and the direction of a tab, for its label (C2-X-044).
fn locale(tab: &Node<'_>) -> Vec<Attribute> {
    let lang = match tab {
        Node::BlockExtension(ext) => ext.lang,
        _ => None,
    };
    let fields = [("lang", lang), ("dir", tab.dir())];
    let written = fields
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)));
    written
        .map(|(name, value)| Attribute::new(name, crate::html::url::filter_value(name, value)))
        .collect()
}

fn selected(tabs: &[Node<'_>]) -> usize {
    tabs.iter()
        .position(|tab| {
            tab.attrs().is_some_and(|attrs| {
                attrs
                    .key_values
                    .iter()
                    .any(|(key, _)| key.eq_ignore_ascii_case("selected"))
            })
        })
        .unwrap_or(0)
}

/// The standard tabs renderer for one node.
pub(crate) struct Tabs<'s, 'n, 'a> {
    pub origin: &'s NodeOrigin<'s, 's>,
    pub places: &'s Places<'n, 'a>,
    pub cx: &'s RenderContext<'s>,
    pub aria: bool,
}

impl<'n, 'a> Tabs<'_, 'n, 'a> {
    fn label(&self, tab: &Node<'_>, at: usize) -> String {
        match slot(tab, "title") {
            Some(title) if !title.is_empty() => self.origin.plain_text(title),
            _ => format!("Tab {}", at + 1),
        }
    }

    fn title(&self, tab: &'n Node<'a>, at: usize) -> Output {
        match slot(tab, "title") {
            Some(title) if !title.is_empty() => self.places.inlines(title),
            _ => Output::text(format!("Tab {}", at + 1)),
        }
    }

    fn body(&self, tab: &'n Node<'a>) -> Output {
        self.places
            .blocks(slot(tab, "body").unwrap_or_default(), None)
    }

    fn static_tabs(&self, tabs: &'n [Node<'a>]) -> Vec<Output> {
        tabs.iter()
            .enumerate()
            .filter_map(|(at, tab)| {
                if !matches!(tab, Node::BlockExtension(_)) {
                    return None;
                }
                let title = self.title(tab, at);
                Some(
                    Element::new("section")
                        .with_attributes(panel(tab, "tabs-panel", self.cx))
                        .with_child(
                            Element::new("h3")
                                .with_attribute("class", "tabs-label")
                                .with_child(title),
                        )
                        .with_child(self.body(tab))
                        .into(),
                )
            })
            .collect()
    }

    fn css_controls(&self, tabs: &'n [Node<'a>], selected: usize, group: &str) -> Vec<Output> {
        let mut controls = Vec::new();
        for (at, tab) in tabs.iter().enumerate() {
            if !matches!(tab, Node::BlockExtension(_)) {
                continue;
            }
            let title = self.title(tab, at);
            let id = format!("{group}-{at}");
            let mut input = Element::new("input")
                .with_attribute("type", "radio")
                .with_attribute("name", group)
                .with_attribute("id", &id);
            if at == selected {
                input = input.with_flag("checked");
            }
            controls.push(input.into());
            controls.push(
                Element::new("label")
                    .with_attribute("for", id)
                    .with_attributes(locale(tab))
                    .with_child(title)
                    .into(),
            );
        }
        controls
    }

    fn css_panels(&self, tabs: &'n [Node<'a>]) -> Vec<Output> {
        tabs.iter()
            .enumerate()
            .filter_map(|(at, tab)| {
                if !matches!(tab, Node::BlockExtension(_)) {
                    return None;
                }
                let label = self.label(tab, at);
                let mut attrs = panel(tab, "tab-panel", self.cx);
                let generated = unauthored(&attrs, "group", "aria-label", &label);
                attrs.extend(generated.into_iter().flatten());
                Some(
                    Element::new("div")
                        .with_attributes(attrs)
                        .with_child(self.body(tab))
                        .into(),
                )
            })
            .collect()
    }

    fn aria_controls(&self, tabs: &'n [Node<'a>], selected: usize, group: &str) -> Vec<Output> {
        tabs.iter()
            .enumerate()
            .filter_map(|(at, tab)| {
                if !matches!(tab, Node::BlockExtension(_)) {
                    return None;
                }
                let title = self.title(tab, at);
                let id = format!("{group}-{at}");
                let mut button = Element::new("button")
                    .with_attribute("type", "button")
                    .with_attribute("role", "tab")
                    .with_attribute("id", &id)
                    .with_attribute("aria-selected", (at == selected).to_string())
                    .with_attribute("aria-controls", panel_id(tab, &id))
                    .with_attributes(locale(tab));
                if at != selected {
                    button = button.with_attribute("tabindex", "-1");
                }
                Some(button.with_child(title).into())
            })
            .collect()
    }

    fn aria_panels(&self, tabs: &'n [Node<'a>], selected: usize, group: &str) -> Vec<Output> {
        tabs.iter()
            .enumerate()
            .filter_map(|(at, tab)| {
                if !matches!(tab, Node::BlockExtension(_)) {
                    return None;
                }
                let id = format!("{group}-{at}");
                let panel = Element::new("div").with_attributes(aria_panel(
                    tab,
                    &id,
                    at != selected,
                    self.cx,
                ));
                Some(panel.with_child(self.body(tab)).into())
            })
            .collect()
    }

    pub(crate) fn render(
        &self,
        node: &'n Node<'a>,
        next_group: &dyn Fn(usize) -> String,
    ) -> Result<Output, Error> {
        if !matches!(node, Node::BlockExtension(_)) {
            return Err(Error::option("renderer", "tabs need a block extension"));
        }
        let tabs = slot(node, "tabs").unwrap_or_default();
        let children = if self.cx.mode() == Mode::Static {
            self.static_tabs(tabs)
        } else {
            let selected = selected(tabs);
            let group = next_group(tabs.len());
            let (mut children, panels) = if self.aria {
                (
                    self.aria_controls(tabs, selected, &group),
                    self.aria_panels(tabs, selected, &group),
                )
            } else {
                (
                    self.css_controls(tabs, selected, &group),
                    self.css_panels(tabs),
                )
            };
            children.extend(panels);
            children
        };
        Ok(Element::new("div")
            .with_attributes(wrapper(&self.origin.shell(node), self.cx, self.aria))
            .with_children(children)
            .into())
    }
}
