//! Inline elements (C2-H-069, C2-H-072 to C2-H-101, C2-H-139 to C2-H-142).

mod badge;
mod lines;
mod links;
mod walk;

pub(super) use lines::hide_comment_lines;
use links::attr_text;
pub(super) use links::{KeyOrigin, Merged};
pub(crate) use links::{bare_or_quoted, block_text};
pub(super) use walk::Step;
use walk::Work;

use super::Renderer;
use super::attrs::El;
use super::block::attr_str;
use super::{esc, url};
use crate::ast::{self, Attrs, Node};

use crate::resolve::order::addr;
#[cfg(test)]
use crate::social::encode_social_name;

use std::borrow::Cow;
use std::fmt::Write as _;

type SemanticTag = (&'static str, Option<&'static str>, String);

fn span_citation(s: &ast::Span, found: &mut Vec<SemanticTag>) -> Option<String> {
    // A valued citation supplies the outer quote's source, while a bare
    // citation keeps its inner element meaning (C2-X-066).
    let valued_cite = found.last().is_some_and(|(key, _, _)| *key == "q")
        && s.attrs.as_ref().is_some_and(|attrs| {
            attrs
                .key_values
                .iter()
                .any(|(key, value)| *key == "cite" && !value.is_empty())
        });
    if valued_cite {
        found
            .iter()
            .position(|(key, _, _)| *key == "cite")
            .map(|at| found.remove(at).2)
    } else {
        None
    }
}

fn wrapper_tag(n: &Node) -> Option<&'static str> {
    Some(match n {
        Node::Emphasis(_) => "em",
        Node::Strong(_) => "strong",
        Node::Underline(_) => "u",
        Node::Strike(_) => "s",
        Node::Highlight(_) => "mark",
        Node::Superscript(_) => "sup",
        Node::Subscript(_) => "sub",
        Node::Insert(_) => "ins",
        Node::Delete(_) => "del",
        Node::SmallCaps(_) => "span",
        _ => return None,
    })
}

/// C2-H-210: the revision keys on `<ins>` and `<del>`, and on a comment span.
const REVISION_KEYS: &[(&str, &str)] = &[("author", "data-author")];
const COMMENT_REVISION_KEYS: &[(&str, &str)] =
    &[("author", "data-author"), ("datetime", "data-datetime")];

fn span_value(s: &ast::Span<'_>, key: &str, exact: bool) -> Option<String> {
    s.attrs
        .as_ref()
        .and_then(|attrs| {
            attrs.key_values.iter().find(|(name, _)| {
                if exact {
                    *name == key
                } else {
                    name.eq_ignore_ascii_case(key)
                }
            })
        })
        .map(|(name, value)| url::filter_value(name, value).to_string())
}

/// The C2-H-075 span keys from inside out, with the attribute each value fills.
pub(crate) const CORE_SEMANTIC_KEYS: crate::api::extensions::KeyList = &[
    ("abbr", Some("title")),
    ("time", Some("datetime")),
    ("kbd", None),
];

impl<'r, 'a> Renderer<'r, 'a> {
    /// The inline content of a leaf with its comment-only lines and one break
    /// beside each left out (C2-H-069).
    pub(super) fn leaf(&mut self, nodes: &'r [Node<'a>]) -> String {
        let mut out = String::new();
        self.leaf_into(nodes, &mut out);
        out
    }

    /// `leaf`, appended to `out`.
    pub(super) fn leaf_into(&mut self, nodes: &'r [Node<'a>], out: &mut String) {
        // Gap G-020: children degraded at the nesting bound keep their breaks.
        if !self.past_bound() {
            hide_comment_lines(nodes, &mut self.hidden);
        }
        self.inlines(nodes, out);
    }

    /// A quote that carries the glyph of its kind takes that of a registered `smartQuotes`.
    fn quote_glyph<'s>(&'s self, s: &'s ast::SmartPunctuation<'_>) -> &'s str {
        crate::resolve::plain::quote_glyph(
            s.kind,
            s.glyph,
            self.opts
                .smart_typography
                .then(|| self.hook.and_then(|h| h.quotes()))
                .flatten(),
        )
    }

    fn inline(&mut self, n: &'r Node<'a>, out: &mut String, work: &mut Work<'r, 'a>) {
        if !self.hidden.is_empty() && self.hidden.contains(&addr(n)) {
            if matches!(n, Node::Comment(_)) && !self.profile_allows(n, false) {
                self.profile_loss(n, false);
            }
            return;
        }
        if !self.profile_allows(n, false) {
            self.degrade_inline(n, out);
            return;
        }
        self.inline_inner(n, out, work);
    }

    fn inline_inner(&mut self, n: &'r Node<'a>, out: &mut String, work: &mut Work<'r, 'a>) {
        if self.simple_inline(n, out) {
            return;
        }
        match n {
            Node::Link(l) => self.link(n, l, out, work),
            Node::Autolink(a) => self.autolink(n, a, out),
            Node::Image(i) => self.image(n, i, None, out),
            Node::FootnoteRef(_) | Node::InlineFootnote(_) => self.note_mark(n, out),
            Node::Xref(x) => self.xref(n, x, out),
            Node::Span(s) => self.span(n, s, out, work),
            Node::Math(m) => self.math(n, m, out),
            _ => self.inline_inner_other(n, out, work),
        }
    }

    #[inline]
    fn inline_inner_other(&mut self, n: &'r Node<'a>, out: &mut String, work: &mut Work<'r, 'a>) {
        match n {
            Node::Abbreviation(a) => self.abbreviation(n, a, out),
            // Gap HTML-018: a label is the visible text, written without the at-sign.
            Node::Mention(m) => {
                let b = Badge {
                    class: "mention",
                    name: m.target,
                    attrs: m.attrs,
                    lang: m.lang,
                    dir: m.dir,
                };
                self.badge(
                    n,
                    &b,
                    if m.label.is_some() { "" } else { "@" },
                    m.label.unwrap_or(m.target),
                    out,
                );
            }
            Node::Tag(t) => {
                let b = Badge {
                    class: "tag",
                    name: t.name,
                    attrs: t.attrs,
                    lang: t.lang,
                    dir: t.dir,
                };
                self.badge(n, &b, "#", t.name, out);
            }
            Node::Symbol(s) => {
                let mut inner = String::new();
                match self.opts.symbols.get(s.name) {
                    Some(v) => inner.push_str(v),
                    None => esc::text(&format!(":{}:", s.name), &mut inner),
                }
                self.wrap_span(n, s.attrs, s.lang, s.dir, &inner, out);
            }
            Node::RawInline(r) => self.raw_inline(n, r, out),
            Node::InlineExtension(e) => self.inline_extension(n, e, out, work),
            Node::Ruby(r) => self.ruby(n, r, out, work),
            _ => self.wrapper(n, out, work),
        }
    }

    fn abbreviation(&mut self, n: &Node<'a>, a: &ast::Abbreviation<'a>, out: &mut String) {
        // C2-N-055: `files` knows whose definitions apply; the flattened document also holds those of its includes.
        let defined = match self.files {
            Some(files) => files.abbr(n, a.key),
            None => self.abbreviation_definitions.get(a.key).copied(),
        };
        match (defined.or(a.expansion), self.in_abbr) {
            (Some(e), 0) if self.charge_derived(e.len(), n) => {
                let mut el = El::new(a.attrs, a.lang).with_dir(a.dir);
                el.structural.push(("title", Some((*e).into())));
                out.push_str("<abbr");
                el.write_into(self.filter_of(n), out);
                out.push('>');
                esc::text(a.key, out);
                out.push_str("</abbr>");
            }
            _ => esc::text(a.key, out),
        }
    }

    fn ruby(
        &mut self,
        n: &Node<'a>,
        r: &'r ast::Ruby<'a>,
        out: &mut String,
        work: &mut Work<'r, 'a>,
    ) {
        let _ = write!(
            out,
            "<ruby{}>",
            El::new(r.attrs, r.lang)
                .with_dir(r.dir)
                .write(self.filter_of(n))
        );
        work.push(Step::Close("ruby"));
        for pair in r.pairs.iter().rev() {
            if let Node::RubyPair(p) = pair {
                work.push(Step::Literal("</rt><rp>)</rp>"));
                work.children(p.annotation);
                work.push(Step::Literal("<rp>(</rp><rt>"));
                work.children(p.base);
            }
        }
    }

    /// A text node; in a line-block line it keeps its whitespace (C2-H-043).
    fn text(&mut self, s: &str, out: &mut String) {
        if let Some(lead) = self.verse {
            if !s.is_empty() {
                self.verse = Some(false);
            }
            esc::verse(s, lead, out);
        } else {
            esc::text(s, out);
        }
    }

    /// The nodes without children or attributes of their own.
    fn simple_inline(&mut self, n: &Node, out: &mut String) -> bool {
        match n {
            Node::Text(t) => self.text(t.value, out),
            Node::SoftBreak(_) => out.push_str(soft_break(self.opts.soft_break)),
            Node::HardBreak(_) => out.push_str("<br>\n"),
            Node::NonBreakingSpace(_) => out.push_str("&nbsp;"),
            Node::SmartPunctuation(s) => {
                if self.opts.smart_typography {
                    esc::text(self.quote_glyph(s), out);
                } else {
                    esc::text(s.source, out);
                }
            }
            Node::Comment(_) => {}
            Node::CriticComment(c) => self.critic_comment(n, c, out),
            Node::CitationGroup(c) => esc::text(c.raw, out),
            Node::CaptionNumber(c) => match c.n {
                Some(v) if self.opts.roundtrip => {
                    let _ = write!(out, "<span data-carve-caption-number>{v}</span>");
                }
                Some(v) => out.push_str(&v.to_string()),
                None => out.push('#'),
            },
            _ => return false,
        }
        true
    }

    /// C2-H-210: the span of an editorial comment.
    fn critic_comment(&mut self, n: &Node<'_>, c: &ast::CriticComment<'_>, out: &mut String) {
        if c.attrs.is_none() && c.lang.is_none() && c.dir.is_none() {
            out.push_str("<span class=\"critic-comment\">");
        } else {
            out.push_str("<span");
            let mut el = El::new(c.attrs, c.lang).with_dir(c.dir);
            el.base.push("critic-comment".into());
            el.rename = COMMENT_REVISION_KEYS;
            el.write_into(self.filter_of(n), out);
            out.push('>');
        }
        esc::text(c.value, out);
        out.push_str("</span>");
    }

    /// Elements that wrap their children (C2-H-072).
    fn wrapper(&mut self, n: &'r Node<'a>, out: &mut String, work: &mut Work<'r, 'a>) {
        let Some(tag) = wrapper_tag(n) else {
            match n {
                Node::Code(c) => {
                    out.push_str("<code");
                    let snippet = self.snippet_tail(n);
                    if c.attrs.is_some() || c.lang.is_some() || c.dir.is_some() || snippet.is_some()
                    {
                        let mut el = El::new(c.attrs, c.lang).with_dir(c.dir);
                        el.snippet = snippet;
                        el.write_into(self.filter_of(n), out);
                    }
                    out.push('>');
                    esc::text(c.value, out);
                    out.push_str("</code>");
                }
                Node::LiteralInline(l) => {
                    let inner = esc::text_str(l.value);
                    if l.attrs.is_some_and(|a| !a.is_empty()) || l.lang.is_some() || l.dir.is_some()
                    {
                        self.wrap_span(n, l.attrs, l.lang, l.dir, &inner, out);
                    } else {
                        out.push_str(&inner);
                    }
                }
                _ => {
                    if let Some(c) = n.children() {
                        work.children(c);
                    }
                }
            }
            return;
        };
        out.push('<');
        out.push_str(tag);
        self.wrapper_attrs(n, out);
        out.push('>');
        work.push(Step::Close(tag));
        if let Some(c) = n.children() {
            work.children(c);
        }
    }

    /// The attributes of a wrapper element; nothing for a bare one.
    fn wrapper_attrs(&mut self, n: &Node<'_>, out: &mut String) {
        let (attrs, lang, dir) = (n.attrs(), lang_of(n), n.dir());
        let small = matches!(n, Node::SmallCaps(_));
        let snippet = self.snippet_tail(n);
        if attrs.is_none() && lang.is_none() && dir.is_none() && !small && snippet.is_none() {
            return;
        }
        let mut el = El::new(attrs, lang).with_dir(dir);
        el.snippet = snippet;
        if small {
            el.base.push("smallcaps".into());
        }
        if matches!(n, Node::Insert(_) | Node::Delete(_)) {
            el.rename = REVISION_KEYS;
        }
        el.write_into(self.filter_of(n), out);
    }

    fn wrap_span(
        &mut self,
        n: &Node<'_>,
        attrs: Option<&Attrs>,
        lang: Option<&str>,
        dir: Option<&str>,
        inner: &str,
        out: &mut String,
    ) {
        if attrs.is_some_and(|a| !a.is_empty()) || lang.is_some() || dir.is_some() {
            let _ = write!(
                out,
                "<span{}>{inner}</span>",
                El::new(attrs, lang).with_dir(dir).write(self.filter_of(n))
            );
        } else {
            out.push_str(inner);
        }
    }

    /// C2-H-086, C2-H-088.
    fn note_mark(&mut self, n: &'r Node<'a>, out: &mut String) {
        let Some(num) = self
            .order
            .number
            .get(&addr(n))
            .copied()
            .or_else(|| match n {
                Node::FootnoteRef(r) => r
                    .number
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| *n > 0),
                Node::InlineFootnote(r) => r
                    .number
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| *n > 0),
                _ => None,
            })
        else {
            if let Node::FootnoteRef(r) = n {
                esc::text(&format!("[^{}]", r.key), out);
                out.push_str(&attr_text(r.attrs, r.lang));
            }
            return;
        };
        let mut el = El::new(n.attrs(), lang_of(n)).with_dir(n.dir());
        let f = self.filter_of(n);
        el.element = Some("a");
        el.id = self
            .mark_ids
            .get(&addr(n))
            .map(|s| Cow::Borrowed(s.as_str()))
            .or_else(|| n.attrs().and_then(|a| a.id).map(Cow::Borrowed));
        el.id_first = el.id.is_some();
        let href = match self.note_target(num - 1) {
            Some(id) => format!("#{id}"),
            None => format!("#fn{num}"),
        };
        el.structural.push(("href", Some(href.into())));
        el.structural.push(("role", Some("doc-noteref".into())));
        if let (true, Node::FootnoteRef(r)) = (self.opts.roundtrip, n) {
            el.carriers
                .push(("data-carve-footnote-label", Some(r.key.into())));
        }
        if self.in_link > 0
            && let Some(mark) = self.moved_note_mark(n)
        {
            el.carriers
                .push(("data-carve-snippet-mark", Some(mark.to_string().into())));
        }
        let target = if self.in_link > 0 {
            &mut self.pending
        } else {
            out
        };
        target.push_str("<a");
        el.write_into(f, target);
        let _ = write!(target, "><sup>{num}</sup></a>");
    }

    /// C2-H-095 to C2-H-097.
    fn xref(&mut self, n: &'r Node<'a>, x: &ast::Xref, out: &mut String) {
        let Some(href) = x.href.filter(|href| !self.hidden_heading(href)) else {
            esc::text(&format!("</#{}>", x.key), out);
            return;
        };
        let target = href.strip_prefix('#').unwrap_or(x.key);
        let cost = self
            .xref_label_text(target, x.display)
            .map_or(x.key.len(), str::len);
        let generated = self.charge_derived(cost, n);
        if self.in_link > 0 {
            self.xref_label(target, x.key, x.display, generated, out);
            return;
        }
        let mut el = El::new(x.attrs, x.lang).with_dir(x.dir);
        el.element = Some("a");
        el.structural
            .push(("href", Some(self.destination(href, n))));
        if self.opts.roundtrip {
            el.carriers.push(("data-carve-xref", None));
        }
        out.push_str("<a");
        el.write_into(self.filter_of(n), out);
        out.push('>');
        self.xref_label(target, x.key, x.display, generated, out);
        out.push_str("</a>");
    }

    fn xref_label(
        &self,
        target: &str,
        key: &str,
        display: Option<ast::XrefDisplay>,
        generated: bool,
        out: &mut String,
    ) {
        if generated && let Some(text) = self.xref_label_text(target, display) {
            out.push_str(text);
        } else {
            esc::text(key, out);
        }
    }

    /// C2-H-075, C2-H-099, C2-H-175.
    fn span(
        &mut self,
        n: &Node<'a>,
        s: &'r ast::Span<'a>,
        out: &mut String,
        work: &mut Work<'r, 'a>,
    ) {
        let keys = self
            .hook
            .and_then(super::ExtensionHook::semantic_keys)
            .unwrap_or(CORE_SEMANTIC_KEYS);
        let mut found: Vec<SemanticTag> = keys
            .iter()
            .filter_map(|&(key, target)| span_value(s, key, true).map(|v| (key, target, v)))
            .collect();
        let citation = span_citation(s, &mut found);
        let mut el = El::new(s.attrs, s.lang).with_dir(s.dir);
        el.skip_semantic_keys = keys;
        el.snippet = self.snippet_tail_of(s);
        if let Some(value) = citation {
            el.structural.push(("cite", Some(value.into())));
        }
        let Some(((outer, target, value), inner)) = found.split_last() else {
            out.push_str("<span");
            el.write_into(self.filter_of(n), out);
            out.push('>');
            work.push(Step::Close("span"));
            work.children(s.children);
            return;
        };
        // Gap HTML-010: emptiness is tested before the value filter, as the oracle does.
        // The authored key is a remaining attribute of the outermost element and wins there.
        if let Some(t) = target
            && !value.is_empty()
            && span_value(s, t, false).is_none()
        {
            el.structural.push((t, Some(value.clone().into())));
        }
        let _ = write!(out, "<{outer}{}>", el.write(self.filter_of(n)));
        for (tag, target, value) in inner.iter().rev() {
            out.push('<');
            out.push_str(tag);
            if let Some(t) = target
                && !value.is_empty()
            {
                let _ = write!(out, " {t}=\"{}\"", attr_str(value));
            }
            out.push('>');
        }
        for (tag, _, _) in found.iter().rev() {
            work.push(Step::Close(tag));
        }
        if found.first().is_some_and(|f| f.0 == "abbr") {
            self.in_abbr += 1;
            work.push(Step::LeaveAbbr);
        }
        work.children(s.children);
    }

    /// C2-H-072, C2-H-151, C2-H-168.
    fn math(&mut self, n: &Node<'a>, m: &ast::Math, out: &mut String) {
        let mut el = El::new(m.attrs, m.lang).with_dir(m.dir);
        el.base.push("math".into());
        el.base
            .push(if m.display { "display" } else { "inline" }.into());
        el.generated.push(("role", Some("math".into())));
        let (open, close) = if m.display {
            ("\\[", "\\]")
        } else {
            ("\\(", "\\)")
        };
        let _ = write!(out, "<span{}>{open}", el.write(self.filter_of(n)));
        esc::text(m.value, out);
        let _ = write!(out, "{close}</span>");
        if let (true, Some(n), Some(p)) = (m.display, m.number, &m.number_prefix) {
            let _ = write!(
                out,
                " <span class=\"equation-number\">{} {n}</span>",
                esc::text_str(p)
            );
        }
    }

    /// C2-H-051, C2-H-053, C2-H-054.
    fn raw_inline(&mut self, n: &Node<'_>, r: &ast::RawInline, out: &mut String) {
        if r.format != "html" {
            self.losses.push("raw-format-dropped");
            self.raw_losses.push(super::RawLoss {
                kind: "inline",
                format: r.format.to_string(),
                pos: r.pos,
                file: self.file_of(r.pos.as_ref()),
                site: crate::resolve::order::addr(n),
                path: None,
            });
            return;
        }
        let open = if self.opts.roundtrip && !self.opts.raw_html {
            "<span data-carve-raw=\"html\">"
        } else {
            ""
        };
        out.push_str(open);
        if self.opts.raw_html {
            out.push_str(r.value);
        } else {
            self.opts.note_escaped_raw_html();
            esc::text(r.value, out);
        }
        if self.opts.roundtrip && !self.opts.raw_html {
            out.push_str("</span>");
        }
    }

    /// C2-H-076.
    fn inline_extension(
        &mut self,
        n: &'r Node<'a>,
        e: &'r ast::InlineExtension<'a>,
        out: &mut String,
        work: &mut Work<'r, 'a>,
    ) {
        if e.name.contains('.') {
            match self.hooked(n, false, Some(out), 0) {
                Some(true) => return,
                Some(false) => {}
                None => self.extension_loss(super::extension_loss::FALLBACK, n),
            }
            let wrapped = super::wraps_fallback(n);
            if wrapped {
                let el = El::new(e.attrs, e.lang).with_dir(e.dir);
                let _ = write!(out, "<span{}>", el.write(self.filter_of(n)));
            }
            if wrapped {
                work.push(Step::Close("span"));
            }
            work.push(Step::Fallback(self.fallback_file));
            self.enter_fallback(n);
            work.children(e.fallback.as_deref().unwrap_or_default());
            return;
        }
        let mut el = El::new(e.attrs, e.lang).with_dir(e.dir);
        el.base.push(format!("ext-{}", e.name));
        out.push_str("<span");
        el.write_into(self.filter_of(n), out);
        out.push('>');
        work.push(Step::Close("span"));
        work.children(e.children);
    }
}

fn lang_of<'a>(n: &Node<'a>) -> Option<&'a str> {
    match n {
        Node::Emphasis(x) => x.lang,
        Node::Strong(x) => x.lang,
        Node::Underline(x) => x.lang,
        Node::Strike(x) => x.lang,
        Node::Highlight(x) => x.lang,
        Node::Superscript(x) => x.lang,
        Node::Subscript(x) => x.lang,
        Node::Insert(x) => x.lang,
        Node::Delete(x) => x.lang,
        Node::SmallCaps(x) => x.lang,
        Node::FootnoteRef(x) => x.lang,
        Node::InlineFootnote(x) => x.lang,
        _ => None,
    }
}

/// A mention or a tag as C2-H-100 writes it.
struct Badge<'n> {
    class: &'static str,
    name: &'n str,
    attrs: Option<&'n Attrs<'n>>,
    lang: Option<&'n str>,
    dir: Option<&'n str>,
}

/// C2-H-203: the HTML of a soft break.
const fn soft_break(mode: crate::options::SoftBreak) -> &'static str {
    match mode {
        crate::options::SoftBreak::Newline => "\n",
        crate::options::SoftBreak::Space => " ",
        crate::options::SoftBreak::Br => "<br>\n",
    }
}

#[cfg(test)]
mod attribute_text_tests {
    use super::bare_or_quoted;

    #[test]
    fn c2_h_139_quotes_only_the_listed_characters_and_whitespace() {
        for bare in ["\u{feff}", "\u{85}", "\u{a0}", "\u{2000}", "\u{2028}", "\u{c}", "\r"] {
            assert_eq!(bare_or_quoted(bare), bare);
        }
        for quoted in [" ", "\t", "\n", "'", "|", "}"] {
            assert_eq!(bare_or_quoted(quoted), format!("\"{quoted}\""));
        }
        assert_eq!(bare_or_quoted("a\"\\"), "\"a\\\"\\\\\"");
    }
}

#[cfg(test)]
mod social_tests {
    use super::encode_social_name;

    #[test]
    fn c2_h_126_encodes_utf8_and_preserves_the_allowed_ascii_set() {
        assert_eq!(
            encode_social_name("A-é /-_.!~*'()"),
            "A-%C3%A9%20%2F-_.!~*'()"
        );
    }
}
