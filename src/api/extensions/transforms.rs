//! The document transforms of carve-js#5070 (C2-X-053): `defaultAttributes`,
//! `tabNormalize` and `inlineFootnotesToParentheses`.

use super::{Bundle, declaration};
use crate::api::extension::EngineTransform;
use crate::api::extension::engine_transform;
use crate::api::{DocumentTransform, Error, Extension, Tree};
use serde_json::{Map, Value, json};

/// The options of [`default_attributes`]: per node type (its AST schema
/// `type`), attributes merged under the authored ones. `class` adds classes,
/// `id` sets a missing id, any other key a missing pair.
///
/// ```
/// use carve::api::extensions::{DefaultAttributesOptions, default_attributes};
///
/// let bundle = default_attributes(
///     DefaultAttributesOptions::default()
///         .with_attribute("table", "class", "table striped")
///         .with_attribute("image", "loading", "lazy"),
/// );
/// # let _ = bundle;
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct DefaultAttributesOptions {
    types: Vec<TypeDefaults>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TypeDefaults {
    node_type: String,
    attributes: Vec<(String, String)>,
}

impl DefaultAttributesOptions {
    /// These options with one more default attribute for `node_type`; a
    /// later value for the same type and name replaces the earlier one.
    #[must_use]
    pub fn with_attribute(
        mut self,
        node_type: impl Into<String>,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        let node_type = node_type.into();
        let (name, value) = (name.into(), value.into());
        if !self.types.iter().any(|t| t.node_type == node_type) {
            self.types.push(TypeDefaults {
                node_type: node_type.clone(),
                attributes: Vec::new(),
            });
        }
        if let Some(entry) = self.types.iter_mut().find(|t| t.node_type == node_type) {
            match entry.attributes.iter_mut().find(|(n, _)| *n == name) {
                Some(pair) => pair.1 = value,
                None => entry.attributes.push((name, value)),
            }
        }
        self
    }

    fn defaults_of(&self, node_type: &str) -> &[(String, String)] {
        self.types
            .iter()
            .find(|t| t.node_type == node_type)
            .map_or(&[], |t| t.attributes.as_slice())
    }
}

/// The options of [`tab_normalize`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct TabNormalizeOptions {
    /// The spaces each tab becomes, 0 to 16; default 2.
    pub width: usize,
}

impl Default for TabNormalizeOptions {
    fn default() -> Self {
        Self { width: 2 }
    }
}

impl TabNormalizeOptions {
    /// These options with another width.
    #[must_use]
    pub const fn with_width(mut self, width: usize) -> Self {
        self.width = width;
        self
    }
}

/// Runs `edit` on every node list of the view except fallbacks, each list
/// before the nodes in it, and decodes the result.
fn walk(view: &Tree, edit: &dyn Fn(&mut Vec<Value>)) -> Result<Tree, Error> {
    let mut doc: Value = view.value()?;
    let mut pending: Vec<&mut Value> = doc.get_mut("children").into_iter().collect();
    while let Some(v) = pending.pop() {
        match v {
            Value::Array(items) => {
                if items.iter().any(|i| i.get("type").is_some()) {
                    edit(items);
                }
                pending.extend(items.iter_mut());
            }
            Value::Object(map) => {
                for (key, child) in map.iter_mut() {
                    if !matches!(
                        key.as_str(),
                        "fallback" | "source" | "payload" | "props" | "pos" | "attrs"
                    ) {
                        pending.push(child);
                    }
                }
            }
            _ => {}
        }
    }
    // Engine code: only attribute values, code text and inline lists change.
    Tree::trusted_view(doc, view.top.clone())
}

fn bundle(name: &str, transform: Box<dyn EngineTransform>) -> Bundle {
    Bundle {
        extensions: vec![Extension {
            trusted_raw: true,
            declaration: declaration(name, &[]),
            renderers: Vec::new(),
            transform: Some(engine_transform(transform)),
        }],
        host: super::HostFields::default(),
        matchers: Vec::new(),
    }
}

fn apply_defaults(node: &mut Map<String, Value>, defaults: &[(String, String)]) {
    let mut attrs = node
        .get("attrs")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (name, value) in defaults {
        match name.as_str() {
            "class" => {
                let mut list = attrs
                    .get("classes")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for c in value.split(' ').filter(|c| !c.is_empty()) {
                    if !list.iter().any(|x| x == c) {
                        list.push(c.into());
                    }
                }
                if !list.is_empty() {
                    attrs.insert("classes".into(), Value::Array(list));
                }
            }
            "id" => {
                attrs.entry("id").or_insert_with(|| value.as_str().into());
            }
            _ => {
                let mut kv = attrs
                    .get("keyValues")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if !kv
                    .iter()
                    .any(|p| p.get(0).and_then(Value::as_str) == Some(name))
                {
                    kv.push(json!([name, value]));
                    attrs.insert("keyValues".into(), Value::Array(kv));
                }
            }
        }
    }
    if !attrs.is_empty() {
        node.insert("attrs".into(), Value::Object(attrs));
    }
}

struct Defaults(DefaultAttributesOptions);

impl DocumentTransform for Defaults {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        walk(&view, &|nodes| {
            for node in nodes.iter_mut() {
                let Some(map) = node.as_object_mut() else {
                    continue;
                };
                let ty = map.get("type").and_then(Value::as_str).unwrap_or("");
                let defaults = self.0.defaults_of(ty);
                if !defaults.is_empty() {
                    apply_defaults(map, defaults);
                }
            }
        })
    }
}

impl EngineTransform for Defaults {}

/// Default attributes per node type, merged under the authored ones in the
/// render view.
#[must_use]
pub fn default_attributes(options: DefaultAttributesOptions) -> Bundle {
    bundle("carve.defaultAttributes", Box::new(Defaults(options)))
}

struct Tabs(TabNormalizeOptions);

impl DocumentTransform for Tabs {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let spaces = " ".repeat(self.0.width);
        walk(&view, &|nodes| {
            for node in nodes.iter_mut() {
                let code = matches!(
                    node.get("type").and_then(Value::as_str),
                    Some("code_block" | "code")
                );
                if let (true, Some(value)) = (code, node.get_mut("value"))
                    && let Some(text) = value.as_str()
                {
                    *value = text.replace('\t', &spaces).into();
                }
            }
        })
    }
}

impl EngineTransform for Tabs {}

/// Replaces each tab in code blocks and code spans with `width` spaces in
/// the render view.
///
/// # Errors
///
/// [`Error::Option`] for a width above 16.
pub fn tab_normalize(options: TabNormalizeOptions) -> Result<Bundle, Error> {
    if options.width > 16 {
        return Err(Error::option(
            "width",
            "tab width must be an integer from 0 to 16",
        ));
    }
    Ok(bundle("carve.tabNormalize", Box::new(Tabs(options))))
}

struct Parentheses;

impl DocumentTransform for Parentheses {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        walk(&view, &|nodes| {
            if !nodes
                .iter()
                .any(|n| n.get("type").and_then(Value::as_str) == Some("inline_footnote"))
            {
                return;
            }
            let mut out = Vec::with_capacity(nodes.len() + 2);
            for node in nodes.drain(..) {
                if node.get("type").and_then(Value::as_str) != Some("inline_footnote") {
                    out.push(node);
                    continue;
                }
                out.push(json!({"type": "text", "value": " ("}));
                if let Some(children) = node.get("children").and_then(Value::as_array) {
                    out.extend(children.iter().cloned());
                }
                out.push(json!({"type": "text", "value": ")"}));
            }
            *nodes = out;
        })
    }
}

impl EngineTransform for Parentheses {}

/// The options of [`inline_footnotes_to_parentheses`]; it takes none yet.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct InlineFootnotesToParenthesesOptions {}

/// Writes each inline footnote as its content in parentheses after a
/// space, for targets without notes.
#[must_use]
pub fn inline_footnotes_to_parentheses(_options: InlineFootnotesToParenthesesOptions) -> Bundle {
    bundle("carve.inlineFootnotesToParentheses", Box::new(Parentheses))
}
