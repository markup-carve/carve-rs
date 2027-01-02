//! Inline links, image references and roundtrip attributes.
use super::{Attrs, El, Node, Renderer, Step, Work, ast, esc, url};
use crate::ast::{ImageRefForm, LinkRefForm};
use crate::options::Profile;
use crate::tables::PROFILES;
use std::fmt::Write as _;

impl<'r, 'a> Renderer<'r, 'a> {
    /// The rel words of the profile (C2-H-167).
    pub(super) fn rel(&self, el: &mut El<'_>) {
        let profile: &[&str] = PROFILES
            .iter()
            .find(|p| p.name == self.opts.profile.as_str())
            .map_or(&[], |p| p.link_rel);
        let authored = el
            .attrs
            .and_then(|a| {
                a.key_values
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("rel"))
            })
            .map(|(k, v)| url::filter_value(k, v));
        let mut words: Vec<String> = authored
            .iter()
            .flat_map(|v| v.split_ascii_whitespace().map(str::to_string))
            .collect();
        for w in profile {
            if !words.iter().any(|x| x == w) {
                words.push((*w).to_string());
            }
        }
        if authored.is_some() || !words.is_empty() {
            el.skip_keys = &["rel"];
        }
        if !words.is_empty() {
            el.structural.push(("rel", Some(words.join(" ").into())));
        }
    }

    /// C2-H-079, C2-H-081, C2-H-083, C2-H-085, C2-H-088, C2-H-141.
    pub(super) fn link(
        &mut self,
        n: &'r Node<'a>,
        l: &'r ast::Link<'a>,
        out: &mut String,
        work: &mut Work<'r, 'a>,
    ) {
        // A carrier belongs on a span if the link writes no anchor.
        if let Some(tail) = self.snippet_tail(n) {
            work.push(Step::Carrier(out.len(), tail));
        }
        if self.frozen_unresolved_link(l, out, work) {
            return;
        }
        let href = l.href.filter(|href| {
            l.key
                .is_none_or(|key| self.link_definition(n, key).is_some())
                || !self.hidden_heading(href)
        });
        // C2-H-085 before C2-H-081: an unresolved reference writes its ordinary text, inside link text too.
        if let (None, Some(key)) = (href, &l.key) {
            out.push('[');
            work.push(Step::Label(l, l.ref_form, key));
            work.children(l.children);
            return;
        }
        if self.in_link > 0 {
            work.children(l.children);
            return;
        }
        let Some(href) = href else {
            return self.anchor(n, l, "", out, work);
        };
        if let Some(href) = self.refused_destination(n) {
            self.record_denied(href, n);
            esc::text(
                &crate::resolve::plain::text_of_degraded_link(
                    &*l.children,
                    true,
                    &self.charged_xref_labels(),
                ),
                out,
            );
            self.report_derived();
            return;
        }
        self.anchor(n, l, href, out, work);
    }

    /// C2-H-177: a profile may hide a heading after an extension froze its use as a direct link.
    fn frozen_unresolved_link(
        &mut self,
        l: &'r ast::Link<'a>,
        out: &mut String,
        work: &mut Work<'r, 'a>,
    ) -> bool {
        let Some(href) = l.href else { return false };
        if !self.hidden_heading(href) {
            return false;
        }
        let Some(marker) = l.data.and_then(|data| data.as_object()).and_then(|data| {
            data.values()
                .filter_map(|v| v.as_str())
                .find(|v| v.starts_with("heading-reference\0") || v.starts_with("heading-xref\0"))
        }) else {
            return false;
        };
        if let Some(key) = marker.strip_prefix("heading-xref\0") {
            esc::text(&format!("</#{key}>"), out);
        } else if let Some(rest) = marker.strip_prefix("heading-reference\0") {
            let Some((form, key)) = rest.split_at_checked(1) else {
                return false;
            };
            out.push('[');
            let suffix = match form {
                "c" => LinkRefForm::Collapsed,
                "s" => LinkRefForm::Shortcut,
                _ => LinkRefForm::Full,
            };
            work.push(Step::Label(l, Some(suffix), key));
            work.children(l.children);
        }
        true
    }

    fn anchor(
        &mut self,
        n: &'r Node<'a>,
        l: &'r ast::Link<'a>,
        href: &str,
        out: &mut String,
        work: &mut Work<'r, 'a>,
    ) {
        let def = l.key.and_then(|k| self.link_definition(n, k));
        let merged = merge_def(def.and_then(|d| d.attrs), l.attrs);
        let f = self.merged_filter(n, None, def.as_ref(), merged.as_ref());
        let merged = merged.as_ref().map(Merged::attrs);
        let lang = l
            .lang
            .or_else(|| definition_lang(def.and_then(|d| d.lang), &[l.attrs]));
        let mut el = El::new(merged.as_ref(), lang).with_dir(l.dir);
        el.element = Some("a");
        el.structural
            .push(("href", Some(self.destination(href, n))));
        if let Some(t) = l.tooltip.or(def.and_then(|d| d.tooltip)) {
            el.structural.push(("title", Some(t.into())));
        }
        self.rel(&mut el);
        if let (true, Some(key)) = (self.opts.roundtrip, &l.key) {
            el.carriers.push(("data-carve-ref", Some((*key).into())));
            match l.ref_form {
                Some(LinkRefForm::Collapsed) => {
                    el.carriers.push(("data-carve-ref-collapsed", None));
                }
                Some(LinkRefForm::Shortcut) => el.carriers.push(("data-carve-ref-shortcut", None)),
                _ => {}
            }
            push_definition_attrs(&mut el, def.as_ref());
        }
        el.snippet = self.snippet_tail(n);
        out.push_str("<a");
        el.write_into(f, out);
        out.push('>');
        self.in_link += 1;
        let outer = self.snippets;
        if outer.is_some() {
            self.snippets = Some(self.snippet_mark(n));
        }
        work.push(Step::Anchor(outer));
        work.children(l.children);
    }

    pub(super) fn autolink(&mut self, n: &'r Node<'a>, a: &ast::Autolink, out: &mut String) {
        // C2-H-215: an autolink that carries the carriers of its use but writes no `<a>` puts them on a span.
        let Some(tail) = self.snippet_tail(n) else {
            return self.autolink_html(n, a, out);
        };
        let mut html = String::new();
        self.autolink_html(n, a, &mut html);
        if html.starts_with("<a ") {
            out.push_str(&html);
        } else {
            let _ = write!(out, "<span{tail}>{html}</span>");
        }
    }

    /// The destination for which the `comment` profile writes a link as its text (C2-H-163). Inside link text none is
    /// written that could fail (C2-H-081).
    pub(in crate::html) fn refused_destination(&self, n: &Node<'a>) -> Option<&'a str> {
        if self.opts.profile != Profile::Comment || self.in_link > 0 {
            return None;
        }
        let href = match n {
            Node::Link(link) => link.href?,
            Node::Autolink(link) => link.href,
            _ => return None,
        };
        (!url::allowed(href, &self.opts.url_policy)).then_some(href)
    }

    fn autolink_html(&mut self, n: &'r Node<'a>, a: &ast::Autolink, out: &mut String) {
        let text = a.text.unwrap_or(a.href);
        if let Some(href) = self.refused_destination(n) {
            self.record_denied(href, n);
            esc::text(text, out);
            return;
        }
        if self.in_link > 0 {
            esc::text(text, out);
            return;
        }
        let mut el = El::new(a.attrs, a.lang).with_dir(a.dir);
        el.element = Some("a");
        el.snippet = self.snippet_tail(n);
        el.structural
            .push(("href", Some(self.destination(a.href, n))));
        self.rel(&mut el);
        if self.opts.roundtrip {
            el.carriers.push(("data-carve-autolink", None));
        }
        out.push_str("<a");
        el.write_into(self.filter_of(n), out);
        out.push('>');
        esc::text(text, out);
        out.push_str("</a>");
    }

    /// C2-H-080, C2-H-084, C2-H-085.
    pub(in crate::html) fn image(
        &mut self,
        n: &'r Node<'a>,
        i: &'r ast::Image<'a>,
        paragraph: Option<&'r Node<'a>>,
        out: &mut String,
    ) {
        let (paragraph_attrs, paragraph_lang) = match paragraph {
            Some(Node::Paragraph(p)) => (p.attrs, p.lang),
            _ => (None, None),
        };
        if let Some(d) = &i.long_description {
            self.long_desc.push(d);
        }
        // C2-H-080: an unknown alt (neither `alt` nor `decorative`) writes no `alt` attribute.
        let known = i.alt.is_some() || i.decorative == Some(true);
        let alt = if i.decorative == Some(true) {
            ""
        } else {
            i.alt.unwrap_or("")
        };
        let Some(src) = i.src.or(i.key.is_none().then_some("")) else {
            out.push_str("![");
            esc::text(alt, out);
            out.push(']');
            push_label(out, i.ref_form.map(image_suffix), i.key.unwrap_or(""));
            out.push_str(&attr_text(i.attrs, i.lang));
            return;
        };
        let def = i.key.and_then(|k| self.link_definition(n, k));
        let merged = merge_image_attrs(def.and_then(|d| d.attrs), paragraph_attrs, i.attrs);
        let f = self.merged_filter(n, paragraph, def.as_ref(), merged.as_ref());
        let merged = merged.as_ref().map(Merged::attrs);
        // C2-H-141: the definition's language, as its attributes, under the image's and the paragraph's.
        let lang = i.lang.or(paragraph_lang).or_else(|| {
            definition_lang(def.and_then(|d| d.lang), &[i.attrs, paragraph_attrs])
        });
        let mut el = El::new(merged.as_ref(), lang).with_dir(i.dir);
        el.element = Some("img");
        el.structural.push(("src", Some(self.destination(src, n))));
        if known {
            el.structural.push(("alt", Some(alt.into())));
        }
        if let Some(t) = i.tooltip.or(def.and_then(|d| d.tooltip)) {
            el.structural.push(("title", Some(t.into())));
        }
        if let (true, Some(key)) = (self.opts.roundtrip, &i.key) {
            el.carriers.push(("data-carve-ref", Some((*key).into())));
            match i.ref_form {
                Some(ImageRefForm::Collapsed) => {
                    el.carriers.push(("data-carve-ref-collapsed", None));
                }
                Some(ImageRefForm::Shortcut) => el.carriers.push(("data-carve-ref-shortcut", None)),
                _ => {}
            }
            push_definition_attrs(&mut el, def.as_ref());
        }
        out.push_str("<img");
        el.write_into(f, out);
        out.push('>');
    }
}

fn image_suffix(form: ImageRefForm) -> LinkRefForm {
    match form {
        ImageRefForm::Full => LinkRefForm::Full,
        ImageRefForm::Collapsed => LinkRefForm::Collapsed,
        ImageRefForm::Shortcut => LinkRefForm::Shortcut,
    }
}

/// `[key]` for the full form, `[]` for the collapsed one (C2-H-085).
pub(super) fn push_label(out: &mut String, form: Option<LinkRefForm>, key: &str) {
    match form {
        Some(LinkRefForm::Full) => esc::text(&format!("[{key}]"), out),
        Some(LinkRefForm::Collapsed) => out.push_str("[]"),
        Some(LinkRefForm::Shortcut) | None => {}
    }
}

/// The attribute block of an unresolved reference as text (C2-H-139).
pub(super) fn attr_text(attrs: Option<&Attrs>, lang: Option<&str>) -> String {
    esc::text_str(&block_text(attrs, lang))
}

/// C2-H-224: what the definition merged into a reference, so an import can give it back.
fn push_definition_attrs(el: &mut El<'_>, def: Option<&crate::resolve::files::LinkDefinition<'_>>) {
    let text = def.map_or_else(String::new, |d| block_text(d.attrs, d.lang));
    if !text.is_empty() {
        el.carriers
            .push(("data-carve-ref-attrs", Some(text.into())));
    }
}

/// C2-H-139: an attribute block as text, in the fixed order, unescaped.
pub(crate) fn block_text(attrs: Option<&Attrs>, lang: Option<&str>) -> String {
    let mut out = String::new();
    let part = |out: &mut String, sigil: &str, text: &str| {
        out.push(if out.is_empty() { '{' } else { ' ' });
        out.push_str(sigil);
        out.push_str(text);
    };
    if let Some(a) = attrs {
        if let Some(id) = &a.id {
            part(&mut out, "#", id);
        }
        for c in a.classes {
            part(&mut out, ".", c);
        }
    }
    if let Some(l) = lang {
        part(&mut out, ":", l);
    }
    for (k, v) in attrs.map_or(&[][..], |a| a.key_values) {
        part(&mut out, "", k);
        if !v.is_empty() {
            out.push('=');
            push_bare_or_quoted(v, &mut out);
        }
    }
    if !out.is_empty() {
        out.push('}');
    }
    out
}

pub(crate) fn bare_or_quoted(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    push_bare_or_quoted(v, &mut out);
    out
}

fn push_bare_or_quoted(v: &str, out: &mut String) {
    // C2-H-139: whitespace is a space, a tab or a line break, and a lone CR is content (C2-B-010).
    if !v.contains([' ', '\t', '\n', '"', '\'', '\\', '|', '}']) {
        out.push_str(v);
        return;
    }
    out.push('"');
    for c in v.chars() {
        if matches!(c, '\\' | '"') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
}

/// Whose attribute list a key of a reference stands in, and where in that list.
#[derive(Clone, Copy)]
pub(in crate::html) enum KeyOrigin {
    Definition,
    Paragraph(usize),
    Own(usize),
}

/// The attributes of a reference merged with its definition's.
#[derive(Default)]
pub(in crate::html) struct Merged<'a> {
    id: Option<&'a str>,
    classes: Vec<&'a str>,
    pub(in crate::html) key_values: Vec<(&'a str, &'a str)>,
    /// The origin of each entry of `key_values`.
    pub(in crate::html) origins: Vec<KeyOrigin>,
}

impl<'a> Merged<'a> {
    fn attrs(&self) -> Attrs<'_> {
        Attrs {
            id: self.id,
            classes: &self.classes,
            key_values: &self.key_values,
        }
    }

    /// Adds the keys of `attrs` that `keep` admits behind the ones held.
    fn push_keys(
        &mut self,
        attrs: &Attrs<'a>,
        origin: fn(usize) -> KeyOrigin,
        keep: impl Fn(&str) -> bool,
    ) {
        for (index, &(key, value)) in attrs.key_values.iter().enumerate() {
            if keep(key) {
                self.key_values.push((key, value));
                self.origins.push(origin(index));
            }
        }
    }

    /// Drops the entries of `key`, which later attributes replace.
    fn drop_key(&mut self, key: &str) {
        let mut at = 0;
        while let Some((old, _)) = self.key_values.get(at) {
            if old.eq_ignore_ascii_case(key) {
                self.key_values.remove(at);
                self.origins.remove(at);
            } else {
                at += 1;
            }
        }
    }
}

/// C2-H-141: the language of a definition, unless a `lang` key of the reference replaces it.
fn definition_lang<'a>(lang: Option<&'a str>, own: &[Option<&Attrs<'_>>]) -> Option<&'a str> {
    lang.filter(|_| own.iter().flatten().all(|attrs| attrs.get("lang").is_none()))
}

/// C2-H-141: the definition's attributes, then the reference's.
fn merge_def<'a>(def: Option<&Attrs<'a>>, own: Option<&Attrs<'a>>) -> Option<Merged<'a>> {
    if def.is_none() && own.is_none() {
        return None;
    }
    let (def, own) = (
        def.copied().unwrap_or_default(),
        own.copied().unwrap_or_default(),
    );
    let mut merged = Merged {
        id: own.id.or(def.id),
        classes: def.classes.iter().chain(own.classes).copied().collect(),
        ..Merged::default()
    };
    // Gap HTML-011: the definition's keys that the reference does not
    // replace come first, then the reference's keys, as the oracle does.
    merged.push_keys(&def, |_| KeyOrigin::Definition, |key| own.get(key).is_none());
    merged.push_keys(&own, KeyOrigin::Own, |_| true);
    Some(merged)
}

fn merge_image_attrs<'a>(
    definition: Option<&Attrs<'a>>,
    paragraph: Option<&Attrs<'a>>,
    image: Option<&Attrs<'a>>,
) -> Option<Merged<'a>> {
    let mut merged = Merged::default();
    let in_definition: fn(usize) -> KeyOrigin = |_| KeyOrigin::Definition;
    let sources = [
        (definition, in_definition),
        (paragraph, KeyOrigin::Paragraph),
        (image, KeyOrigin::Own),
    ];
    let mut any = false;
    for (attrs, origin) in sources {
        let Some(attrs) = attrs else { continue };
        any = true;
        merged.id = attrs.id.or(merged.id);
        merged.classes.extend(attrs.classes);
        // Gap HTML-011, as `merge_def`: a replaced key moves to where the later attributes write it.
        for (index, &(key, value)) in attrs.key_values.iter().enumerate() {
            merged.drop_key(key);
            merged.key_values.push((key, value));
            merged.origins.push(origin(index));
        }
    }
    any.then_some(merged)
}
