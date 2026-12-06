//! The attributes of one element (C2-H-009 to C2-H-017): order, merging of
//! classes and styles, collisions, carriers and the authored value filter.

use super::{esc, url};
use crate::ast::Attrs;
use std::borrow::Cow;
use std::fmt::Write as _;

/// The 25 names a roundtrip render reserves (C2-H-115, gap HTML-001).
pub const RESERVED: [&str; 25] = [
    "data-marker",
    "data-carve-explicit-id",
    "data-carve-generated-id",
    "data-carve-ref",
    "data-carve-ref-collapsed",
    "data-carve-ref-shortcut",
    "data-carve-ref-attrs",
    "data-carve-autolink",
    "data-carve-footnote-label",
    "data-carve-inline-footnote",
    "data-carve-raw",
    "data-carve-abbreviations",
    "data-carve-label",
    "data-carve-tight",
    "data-carve-loose",
    "data-carve-xref",
    "data-carve-caption-number",
    "data-carve-div",
    "data-carve-line-block",
    "data-carve-src",
    "data-carve-source-level",
    "data-carve-snippet",
    "data-carve-snippet-mark",
    "data-carve-snippet-scope",
    "data-carve-snippets",
];

/// An attribute value; `None` is a bare name (C2-H-117).
pub type Val<'a> = Option<Cow<'a, str>>;

/// The parts of an element's attribute list, written in the order of
/// C2-H-009.
#[derive(Default)]
pub struct El<'a> {
    /// Element name when `name` may create a browser named property.
    pub element: Option<&'static str>,
    pub structural: Vec<(&'static str, Val<'a>)>,
    pub carriers: Vec<(&'static str, Val<'a>)>,
    /// The id the element carries: authored, or the one it owns (a section,
    /// a note mark).
    pub id: Option<Cow<'a, str>>,
    /// C2-H-011: the id stands before the structural attributes.
    pub id_first: bool,
    /// C2-H-011: the class stands first.
    pub class_first: bool,
    pub base: Vec<String>,
    pub trailing: Vec<String>,
    pub attrs: Option<&'a Attrs<'a>>,
    pub lang: Option<&'a str>,
    pub dir: Option<&'a str>,
    /// Generated attributes after the keys; an authored key replaces one.
    pub generated: Vec<(&'static str, Val<'a>)>,
    /// A generated style declaration before an authored style (C2-H-032).
    pub style_before: Option<String>,
    /// Generated declarations after an authored style (C2-H-015, C2-H-057).
    pub style_after: Vec<String>,
    /// Authored keys that win over a structural attribute (C2-H-048, C2-H-075).
    pub authored_wins: &'static [&'static str],
    /// Turns an authored `align` into a style declaration (C2-H-015).
    pub align_style: bool,
    pub source_line: Option<u32>,
    /// Keys left out, beside the reserved ones.
    pub skip_keys: &'static [&'static str],
    /// Semantic span keys match only the authored lower-case spelling (C2-H-075).
    pub skip_semantic_keys: crate::api::extensions::SemanticKeys,
    /// Keys written under another name, in place; an authored key of that
    /// name wins and the renamed one is dropped (C2-H-210).
    pub rename: &'static [(&'static str, &'static str)],
    /// C2-H-215: the carriers of an expanded snippet use, written last.
    pub snippet: Option<String>,
}

/// The render switches the filter reads.
#[derive(Clone, Copy)]
pub struct Filter<'p> {
    pub roundtrip: bool,
    /// C2-H-161: the tokens of a URL list attribute meet the policy too.
    pub policy: Option<&'p crate::options::UrlPolicy>,
    pub id_prefix: &'p str,
}

impl<'a> El<'a> {
    /// An element with the node's authored attributes and language.
    #[must_use]
    pub fn new(attrs: Option<&'a Attrs<'a>>, lang: Option<&'a str>) -> Self {
        El {
            attrs,
            lang,
            id: attrs.and_then(|a| a.id).map(Cow::Borrowed),
            ..El::default()
        }
    }

    /// C2-H-009: the direction follows the language on the same element.
    #[must_use]
    pub fn with_dir(mut self, dir: Option<&'a str>) -> Self {
        self.dir = dir;
        self
    }

    /// Writes ` name="value"` for each attribute.
    #[must_use]
    pub fn write(self, f: Filter<'_>) -> String {
        let mut out = String::new();
        self.write_into(f, &mut out);
        out
    }

    /// `write`, appended to `out`.
    pub fn write_into(mut self, f: Filter<'_>, out: &mut String) {
        if self.is_bare() {
            return;
        }
        let (keys, align_at) = self.keys(f);
        self.write_prefix(f, out);
        self.write_keys(keys, align_at, f, out);
        self.write_generated(f, out);
    }

    fn write_prefix(&mut self, f: Filter<'_>, out: &mut String) {
        if self.class_first {
            self.write_class(out);
        }
        if self.id_first {
            attr(out, "id", self.id.take().as_deref(), f, self.element);
        }
        for (k, v) in self.structural.iter().chain(&self.carriers) {
            attr(out, k, v.as_deref(), f, self.element);
        }
        if let Some(id) = self.id.take() {
            attr(out, "id", Some(&id), f, self.element);
        }
        if !self.class_first {
            self.write_class(out);
        }
        if let Some(lang) = self.lang {
            attr(
                out,
                "lang",
                Some(url::filter_value("lang", lang)),
                f,
                self.element,
            );
        }
        if let Some(dir) = self.dir {
            attr(
                out,
                "dir",
                Some(url::filter_value("dir", dir)),
                f,
                self.element,
            );
        }
    }

    /// C2-H-009: without an authored `style`, the style of an `align` key
    /// stands at `align_at`, the place of that key among the written keys.
    fn write_keys(
        &self,
        keys: Vec<(&str, &str)>,
        align_at: Option<usize>,
        f: Filter<'_>,
        out: &mut String,
    ) {
        let has_style = keys.iter().any(|(k, _)| k.eq_ignore_ascii_case("style"));
        let generated = !has_style && (self.style_before.is_some() || !self.style_after.is_empty());
        let align_at = align_at.filter(|_| generated);
        let len = keys.len();
        for (i, (k, v)) in keys.into_iter().enumerate() {
            if align_at == Some(i) {
                attr(out, "style", Some(&self.merge_style(None)), f, self.element);
            }
            if k.eq_ignore_ascii_case("style") {
                attr(out, k, Some(&self.merge_style(Some(v))), f, self.element);
            } else {
                attr(out, k, Some(v), f, self.element);
            }
        }
        if generated && !matches!(align_at, Some(i) if i < len) {
            attr(out, "style", Some(&self.merge_style(None)), f, self.element);
        }
    }

    fn write_generated(&self, f: Filter<'_>, out: &mut String) {
        for (k, v) in &self.generated {
            attr(out, k, v.as_deref(), f, self.element);
        }
        if let Some(tail) = &self.snippet {
            out.push_str(tail);
        }
        // C2-H-016: the source line stands after the snippet carriers too.
        if let Some(n) = self.source_line {
            out.push_str(" data-source-line=\"");
            let _ = write!(out, "{n}");
            out.push('"');
        }
    }

    fn write_class(&self, out: &mut String) {
        let classes = self.classes();
        if let Some((first, rest)) = classes.split_first() {
            out.push_str(" class=\"");
            esc::attr(first, out);
            for c in rest {
                out.push(' ');
                esc::attr(c, out);
            }
            out.push('"');
        }
    }

    /// No part that writes an attribute: the list is empty.
    fn is_bare(&self) -> bool {
        self.attrs.is_none()
            && self.lang.is_none()
            && self.dir.is_none()
            && self.id.is_none()
            && self.structural.is_empty()
            && self.carriers.is_empty()
            && self.base.is_empty()
            && self.trailing.is_empty()
            && self.generated.is_empty()
            && self.style_before.is_none()
            && self.style_after.is_empty()
            && self.source_line.is_none()
            && self.snippet.is_none()
    }

    fn merge_style(&self, authored: Option<&str>) -> String {
        // C2-H-057: the authored value stays as written; only a following
        // declaration trims it and adds the separator it needs.
        let authored = authored.filter(|a| !a.is_empty()).map(|a| {
            if self.style_after.is_empty() {
                a
            } else {
                a.trim()
            }
        });
        let mut s = match (&self.style_before, authored) {
            (Some(b), Some(a)) => format!("{b}; {a}"),
            (Some(b), None) => b.clone(),
            (None, Some(a)) => a.to_string(),
            (None, None) => String::new(),
        };
        for d in &self.style_after {
            if !s.is_empty() {
                s.push_str(if s.ends_with(';') { " " } else { "; " });
            }
            s.push_str(d);
        }
        s
    }

    /// The authored keys that are written, filtered and with collisions
    /// settled (C2-H-013, C2-H-116, C2-H-161).
    /// With them, the index in that list where the first written `align`
    /// key stood.
    fn keys(&mut self, f: Filter<'_>) -> (Vec<(&'a str, &'a str)>, Option<usize>) {
        let Some(attrs) = self.attrs else {
            return (Vec::new(), None);
        };
        let mut out = Vec::new();
        let mut align_at = None;
        for (k, v) in attrs.key_values {
            if self.skip_key(k) {
                continue;
            }
            if self.align_style && k.eq_ignore_ascii_case("align") {
                let folded = v
                    .trim_matches(|c: char| c.is_ascii_whitespace())
                    .to_ascii_lowercase();
                if matches!(folded.as_str(), "left" | "right" | "center") {
                    self.style_after.push(format!("text-align: {folded};"));
                    align_at.get_or_insert(out.len());
                    continue;
                }
            }
            if self
                .structural
                .iter()
                .any(|(s, _)| s.eq_ignore_ascii_case(k))
            {
                if !self.authored_wins.iter().any(|w| w.eq_ignore_ascii_case(k)) {
                    continue;
                }
                self.structural.retain(|(s, _)| !s.eq_ignore_ascii_case(k));
            }
            let k = match self.rename.iter().find(|(from, _)| from == k) {
                Some((_, to))
                    if attrs
                        .key_values
                        .iter()
                        .any(|(a, _)| a.eq_ignore_ascii_case(to)) =>
                {
                    continue;
                }
                Some((_, to)) => *to,
                None => *k,
            };
            self.generated.retain(|(s, _)| !s.eq_ignore_ascii_case(k));
            out.push((k, url::filter_value_in(k, v, f.policy)));
        }
        (out, align_at)
    }

    fn skip_key(&self, key: &str) -> bool {
        (self.lang.is_some() && key.eq_ignore_ascii_case("lang"))
            || (self.dir.is_some() && key.eq_ignore_ascii_case("dir"))
            // C2-H-016: the generated source line replaces an authored one.
            || (self.source_line.is_some() && key.eq_ignore_ascii_case("data-source-line"))
            || url::dropped_name(key)
            || self.skip_keys.iter().any(|s| s.eq_ignore_ascii_case(key))
            || self.skip_semantic_keys.iter().any(|(k, _)| *k == key)
            || RESERVED.iter().any(|r| r.eq_ignore_ascii_case(key))
    }

    fn classes(&self) -> Vec<&str> {
        let authored = self.attrs.map_or(&[] as &[&str], |a| a.classes);
        let mut keep: Vec<&str> = Vec::new();
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let all = self
            .base
            .iter()
            .map(String::as_str)
            .chain(authored.iter().copied().filter(|c| !url::value_fails(c)))
            .chain(self.trailing.iter().map(String::as_str));
        for c in all {
            // A short list is searched; a long one goes through the set.
            if keep.len() == 16 && seen.is_empty() {
                seen.extend(keep.iter().copied());
            }
            let new = if seen.is_empty() {
                !keep.contains(&c)
            } else {
                seen.insert(c)
            };
            if new {
                keep.push(c);
            }
        }
        keep
    }
}

fn attr(out: &mut String, k: &str, v: Option<&str>, f: Filter<'_>, element: Option<&str>) {
    out.push(' ');
    out.push_str(k);
    if let Some(v) = v {
        out.push_str("=\"");
        write_escaped(f.id_prefix, k, v, element, out);
        out.push('"');
    }
}

/// C2-H-223: map the value at the HTML emission boundary, after resolution.
#[must_use]
pub fn prefix_value<'a>(
    prefix: &str,
    name: &str,
    value: &'a str,
    element: Option<&str>,
) -> Cow<'a, str> {
    if prefix.is_empty() {
        return Cow::Borrowed(value);
    }
    if name.eq_ignore_ascii_case("id")
        || (name.eq_ignore_ascii_case("name")
            && element.is_some_and(|e| {
                matches!(
                    e.to_ascii_lowercase().as_str(),
                    "a" | "img" | "form" | "embed" | "iframe" | "object"
                )
            }))
    {
        return Cow::Owned(format!("{prefix}{value}"));
    }
    if name.eq_ignore_ascii_case("href") && value.starts_with('#') && value.len() > 1 {
        return Cow::Owned(format!("#{prefix}{}", &value[1..]));
    }
    if matches!(
        name.to_ascii_lowercase().as_str(),
        "aria-describedby"
            | "aria-labelledby"
            | "aria-controls"
            | "aria-owns"
            | "aria-activedescendant"
            | "aria-details"
            | "aria-errormessage"
            | "aria-flowto"
            | "for"
            | "headers"
            | "list"
            | "form"
            | "itemref"
    ) && !value.is_empty()
    {
        let mut out = String::with_capacity(value.len() + prefix.len());
        let mut in_token = false;
        for ch in value.chars() {
            let space = matches!(ch, '\t' | '\n' | '\u{c}' | '\r' | ' ');
            if !space && !in_token {
                out.push_str(prefix);
            }
            out.push(ch);
            in_token = !space;
        }
        return Cow::Owned(out);
    }
    Cow::Borrowed(value)
}

/// Escape an attribute written outside [`El`] with the same mapping.
#[must_use]
pub fn escaped(prefix: &str, name: &str, value: &str, element: Option<&str>) -> String {
    let mut out = String::new();
    write_escaped(prefix, name, value, element, &mut out);
    out
}

/// Write a mapped attribute into an existing output buffer.
pub fn write_escaped(
    prefix: &str,
    name: &str,
    value: &str,
    element: Option<&str>,
    out: &mut String,
) {
    if prefix.is_empty() {
        esc::attr(value, out);
    } else {
        esc::attr(&prefix_value(prefix, name, value, element), out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs() -> Attrs<'static> {
        Attrs {
            id: Some("i"),
            classes: &["c"],
            key_values: &[("k", "v")],
        }
    }

    #[test]
    fn c2_h_009_fixed_order() {
        let a = attrs();
        let el = El::new(Some(&a), Some("en"));
        assert_eq!(
            el.write(Filter {
                roundtrip: false,
                policy: None,
                id_prefix: "",
            }),
            r#" id="i" class="c" lang="en" k="v""#
        );
    }

    #[test]
    fn c2_h_009_merged_style_keeps_authored_key_position() {
        let a = Attrs {
            key_values: &[("title", "t"), ("style", "color: red"), ("data-z", "z")],
            ..Attrs::default()
        };
        let el = El {
            dir: Some("rtl"),
            style_after: vec!["text-align: left;".into()],
            ..El::new(Some(&a), Some("ar"))
        };
        assert_eq!(
            el.write(Filter {
                roundtrip: false,
                policy: None,
                id_prefix: "",
            }),
            " lang=\"ar\" dir=\"rtl\" title=\"t\" style=\"color: red; text-align: left;\" data-z=\"z\""
        );
    }

    #[test]
    fn c2_h_015_align_follows_authored_style() {
        let a = Attrs {
            key_values: &[("align", "left"), ("style", "color: red")],
            ..Attrs::default()
        };
        let el = El {
            align_style: true,
            ..El::new(Some(&a), None)
        };
        assert_eq!(
            el.write(Filter {
                roundtrip: false,
                policy: None,
                id_prefix: "",
            }),
            r#" style="color: red; text-align: left;""#
        );
    }

    #[test]
    fn c2_h_116_reserved_names_drop_under_roundtrip() {
        let a = Attrs {
            key_values: &[("data-carve-div", "")],
            ..Attrs::default()
        };
        assert_eq!(
            El::new(Some(&a), None).write(Filter {
                roundtrip: true,
                policy: None,
                id_prefix: "",
            }),
            ""
        );
        assert_eq!(
            El::new(Some(&a), None).write(Filter {
                roundtrip: false,
                policy: None,
                id_prefix: "",
            }),
            ""
        );
    }
}
