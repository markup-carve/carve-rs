//! C2-X-085: writes the checked output of an extension renderer with no
//! whitespace of its own, under the core attribute filters.

use super::{ExtensionHook, attrs, esc, url};
use crate::api::{AttributeValue, Element, Output};
use crate::options::UrlPolicy;
use std::borrow::Cow;

const URL_SINKS: &[&str] = &["href", "xlink:href", "src", "action", "poster", "cite"];

/// Whether the host filters an attribute of this name when it writes it:
/// URL sinks, URL lists and `style` (C2-X-085).
pub(crate) fn filtered_by_host(name: &str) -> bool {
    URL_SINKS.iter().any(|s| s.eq_ignore_ascii_case(name))
        || name.eq_ignore_ascii_case("style")
        || crate::tables::URL_LIST_ATTRIBUTES
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(name))
}

/// What one serialization reads besides the output.
pub(super) struct Sink<'h> {
    pub hook: &'h dyn ExtensionHook,
    pub raw_as_text: bool,
    pub policy: &'h UrlPolicy,
    pub id_prefix: &'h str,
    /// The attribute values a URL test blanked (`destination-denied`).
    pub denied: Vec<String>,
    /// The core renders of content nodes, with their losses.
    pub nested: Vec<super::TreeParts>,
}

impl Sink<'_> {
    pub(super) fn write(&mut self, output: &Output, out: &mut String) {
        match output {
            Output::Text(text) => esc::text(text, out),
            Output::Raw(html) if self.raw_as_text => esc::text(html, out),
            Output::Raw(html) => out.push_str(html),
            Output::Fragment(children) => {
                for child in children {
                    self.write(child, out);
                }
            }
            Output::Content(content) => {
                let mut parts = self.hook.content(content);
                out.push_str(&std::mem::take(&mut parts.html));
                self.nested.push(parts);
            }
            Output::Element(element) => self.element(element, out),
        }
    }

    fn element(&mut self, element: &Element, out: &mut String) {
        let name = element.name.as_str();
        out.push('<');
        out.push_str(name);
        for attribute in &element.attributes {
            let key = attribute.name.as_str();
            if url::dropped_name(key) {
                continue;
            }
            out.push(' ');
            out.push_str(key);
            if let AttributeValue::Text(value) = &attribute.value {
                let value = self.value(key, value);
                out.push_str("=\"");
                esc::attr(&self.mapped(name, key, &value), out);
                out.push('"');
            }
        }
        out.push('>');
        if crate::api::extension::is_void_element(name) {
            return;
        }
        for child in &element.children {
            self.write(child, out);
        }
        out.push_str("</");
        out.push_str(name);
        out.push('>');
    }

    /// The value an output attribute is written with: URL sinks under the
    /// policy (C2-H-159, C2-H-160), URL lists and `style` under C2-H-161 and
    /// C2-H-162; any other value is text and is not tested.
    fn value<'v>(&mut self, name: &str, value: &'v str) -> &'v str {
        if URL_SINKS.iter().any(|s| s.eq_ignore_ascii_case(name)) {
            if url::value_fails(value) || !url::allowed(value, self.policy) {
                self.denied.push(value.to_string());
                return "";
            }
            return value;
        }
        if !filtered_by_host(name) {
            return value;
        }
        let filtered = url::filter_value_in(name, value, Some(self.policy));
        if filtered.is_empty()
            && !value.is_empty()
            && !url::filter_value_in(name, value, None).is_empty()
        {
            self.denied.push(value.to_string());
        }
        filtered
    }

    /// C2-H-223: the host maps `idPrefix`; an output `name` is mapped on
    /// every element, as the tabs radio group needs (C2-X-048).
    fn mapped<'v>(&self, element: &str, name: &str, value: &'v str) -> Cow<'v, str> {
        if self.id_prefix.is_empty() {
            return Cow::Borrowed(value);
        }
        if name.eq_ignore_ascii_case("name") {
            return Cow::Owned(format!("{}{value}", self.id_prefix));
        }
        attrs::prefix_value(self.id_prefix, name, value, Some(element))
    }
}
