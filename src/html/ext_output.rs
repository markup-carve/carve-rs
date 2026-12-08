//! C2-X-085: writes the checked output of an extension renderer with no
//! whitespace of its own, under the core attribute filters.

use super::{ExtensionHook, attrs, esc, url};
use crate::api::{AttributeValue, Element, Output};
use crate::options::UrlPolicy;

const URL_SINKS: &[&str] = &["href", "xlink:href", "src", "action", "poster", "cite"];

/// What one serialization reads besides the output.
pub(super) struct Sink<'h> {
    pub hook: &'h dyn ExtensionHook,
    pub raw_as_text: bool,
    pub policy: &'h UrlPolicy,
    pub id_prefix: &'h str,
    /// The attribute values a URL test blanked (`destination-denied`).
    pub denied: Vec<String>,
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
            Output::Content(content) => out.push_str(&self.hook.content_html(content)),
            Output::Element(element) => self.element(element, out),
        }
    }

    fn element(&mut self, element: &Element, out: &mut String) {
        let folded = element.name.to_ascii_lowercase();
        out.push('<');
        out.push_str(&element.name);
        for attribute in &element.attributes {
            let name = attribute.name.as_str();
            if url::dropped_name(name) {
                continue;
            }
            match &attribute.value {
                AttributeValue::Text(value) => {
                    let value = self.value(name, value);
                    out.push(' ');
                    out.push_str(name);
                    out.push_str("=\"");
                    esc::attr(&self.mapped(&folded, name, &value), out);
                    out.push('"');
                }
                _ => {
                    out.push(' ');
                    out.push_str(name);
                }
            }
        }
        out.push('>');
        if crate::api::extension::is_void_element(&folded) {
            return;
        }
        for child in &element.children {
            self.write(child, out);
        }
        out.push_str("</");
        out.push_str(&element.name);
        out.push('>');
    }

    /// The value an output attribute is written with: URL sinks under the
    /// policy (C2-H-159, C2-H-160), URL lists and `style` under C2-H-161 and
    /// C2-H-162; any other value is text.
    fn value(&mut self, name: &str, value: &str) -> String {
        if URL_SINKS.iter().any(|s| s.eq_ignore_ascii_case(name)) {
            if url::value_fails(value) || !url::allowed(value, self.policy) {
                self.denied.push(value.to_string());
                return String::new();
            }
            return value.to_string();
        }
        let filtered = url::filter_value_in(name, value, Some(self.policy));
        if filtered.is_empty()
            && !value.is_empty()
            && !url::filter_value_in(name, value, None).is_empty()
        {
            self.denied.push(value.to_string());
        }
        filtered.to_string()
    }

    /// C2-H-223: the host maps `idPrefix`; an output `name` is mapped on
    /// every element, as the tabs radio group needs (C2-X-048).
    fn mapped(&self, element: &str, name: &str, value: &str) -> String {
        if self.id_prefix.is_empty() {
            return value.to_string();
        }
        if name.eq_ignore_ascii_case("name") {
            return format!("{}{value}", self.id_prefix);
        }
        attrs::prefix_value(self.id_prefix, name, value, Some(element)).into_owned()
    }
}
