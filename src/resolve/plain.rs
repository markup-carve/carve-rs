//! The plain text of inline content (C2-H-143), shared by heading slugs,
//! caption keys, cross-reference text and task labels.

use crate::ast::{Node, SmartPunctuationKind};

use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    // The quote glyphs plain text writes; a render or an export sets them while smart typography is on.
    static TEXT_QUOTES: RefCell<Option<QuoteGlyphs>> = const { RefCell::new(None) };
    static TEXT_SMART: RefCell<bool> = const { RefCell::new(true) };
}

/// Runs `run` with generated plain text writing the same punctuation as the render (C2-H-143).
pub fn with_text_typography<T>(
    smart: bool,
    quotes: Option<&QuoteGlyphs>,
    run: impl FnOnce() -> T,
) -> T {
    let _quotes = crate::scoped::replace(&TEXT_QUOTES, if smart { quotes.cloned() } else { None });
    let _smart = crate::scoped::replace(&TEXT_SMART, smart);
    run()
}

/// What [`with_text_typography`] set on this thread.
pub(crate) fn text_typography() -> (bool, Option<QuoteGlyphs>) {
    (generated_smart(), TEXT_QUOTES.with_borrow(Clone::clone))
}

/// Whether the current render writes smart punctuation as glyphs.
#[must_use]
pub fn generated_smart() -> bool {
    TEXT_SMART.with(|t| *t.borrow())
}

/// How a symbol contributes: nothing (C2-H-143) or the text the caption
/// writes for it (C2-B-208).
#[derive(Clone, Copy)]
pub enum Symbols<'a> {
    Nothing,
    Written(&'a BTreeMap<String, String>),
}

/// Appends the plain text of `nodes` to `out`.
pub fn inline_text(nodes: &[Node], symbols: Symbols<'_>, out: &mut String) {
    inline_text_with_quotes(nodes, symbols, None, out);
}

/// Plain text using the quote glyphs selected by a render host.
pub fn inline_text_with_quotes(
    nodes: &[Node],
    symbols: Symbols<'_>,
    quotes: Option<&QuoteGlyphs>,
    out: &mut String,
) {
    inline_text_styled(nodes, symbols, quotes, true, out);
}

fn inline_text_styled(
    nodes: &[Node],
    symbols: Symbols<'_>,
    quotes: Option<&QuoteGlyphs>,
    smart: bool,
    out: &mut String,
) {
    for n in nodes {
        node_text(n, symbols, quotes, smart, out, Form::Plain);
    }
}

/// Open and close double, open and close single quote, then the apostrophe
/// (C2-X-075, C2-I-105).
pub type QuoteGlyphs = [String; 5];

/// The selected glyph of a smart quote or the apostrophe; other punctuation
/// retains its glyph.
pub fn quote_glyph<'a>(
    kind: SmartPunctuationKind,
    glyph: &'a str,
    quotes: Option<&'a QuoteGlyphs>,
) -> &'a str {
    let Some(quotes) = quotes else {
        return glyph;
    };
    let at = match kind {
        SmartPunctuationKind::LeftDoubleQuote if glyph == "“" => 0,
        SmartPunctuationKind::RightDoubleQuote if glyph == "”" => 1,
        SmartPunctuationKind::LeftSingleQuote if glyph == "‘" => 2,
        SmartPunctuationKind::RightSingleQuote if glyph == "’" => 3,
        SmartPunctuationKind::Apostrophe if glyph == "’" => 4,
        _ => return glyph,
    };
    quotes.get(at).map_or(glyph, String::as_str)
}

/// The plain text of `nodes` as a new string.
#[must_use]
pub fn text_of(nodes: &[Node]) -> String {
    text_of_with_quotes(nodes, None)
}

/// Plain text as the renderer writes it with a host's quote glyphs.
#[must_use]
pub fn text_of_with_quotes(nodes: &[Node], quotes: Option<&QuoteGlyphs>) -> String {
    text_of_with_style(nodes, quotes, true)
}

/// Plain text with the renderer's smart typography setting and quote glyphs.
#[must_use]
pub fn text_of_with_style(nodes: &[Node], quotes: Option<&QuoteGlyphs>, smart: bool) -> String {
    let mut s = String::new();
    inline_text_styled(nodes, Symbols::Nothing, quotes, smart, &mut s);
    s
}

/// The text a resolved cross-reference writes inside degraded text (C2-H-096), unescaped.
pub trait XrefText {
    /// Writes the text of the resolved cross-reference `n`, whose payload is `x`.
    fn resolved_text(&self, n: &Node, x: &crate::ast::Xref, href: &str, out: &mut String);
}

/// Which text the nodes of a list give.
#[derive(Clone, Copy)]
enum Form<'x> {
    /// C2-H-143.
    Plain,
    /// C2-H-165, inside a block degraded as a whole.
    Block(&'x dyn XrefText),
    /// C2-H-165, inside a degraded inline node: a note leaves its mark or its text.
    Inline(&'x dyn XrefText),
}

impl<'x> Form<'x> {
    const fn is_inline(self) -> bool {
        matches!(self, Self::Inline(_))
    }

    /// The texts of the cross-references, for degraded text.
    const fn degraded(self) -> Option<&'x dyn XrefText> {
        match self {
            Self::Plain => None,
            Self::Block(xrefs) | Self::Inline(xrefs) => Some(xrefs),
        }
    }
}

/// C2-H-163, C2-H-165: the text of a link written as text, in the inline forms.
#[must_use]
pub fn text_of_degraded_link(nodes: &[Node], smart: bool, xrefs: &dyn XrefText) -> String {
    let mut s = String::new();
    for n in nodes {
        node_text(n, Symbols::Nothing, None, smart, &mut s, Form::Inline(xrefs));
    }
    s
}

/// C2-H-165: block degradation keeps an image's fallback spelling and a cross-reference's target text (C2-H-096);
/// with `smart` off smart punctuation is its source (C2-H-078).
#[must_use]
pub fn text_of_degraded_block(nodes: &[Node], smart: bool, xrefs: &dyn XrefText) -> String {
    let mut s = String::new();
    for n in nodes {
        node_text(n, Symbols::Nothing, None, smart, &mut s, Form::Block(xrefs));
    }
    s
}

enum TextStep<'r, 'a> {
    List(&'r [Node<'a>]),
    Punctuation(char),
}

fn node_text(
    n: &Node,
    symbols: Symbols<'_>,
    quotes: Option<&QuoteGlyphs>,
    smart: bool,
    out: &mut String,
    form: Form<'_>,
) {
    let degraded = form.degraded();
    let mut pending = Vec::new();
    let mut rest = std::slice::from_ref(n);
    loop {
        while let Some((node, tail)) = rest.split_first() {
            rest = tail;
            if leaf_text(node, symbols, quotes, smart, out, degraded) || note_mark(node, form, out)
            {
                continue;
            }
            match node {
                Node::Ruby(r) => {
                    pending.push(TextStep::List(tail));
                    rest = &[];
                    for pair in r.pairs.iter().rev() {
                        if let Node::RubyPair(p) = pair {
                            pending.push(TextStep::Punctuation(')'));
                            pending.push(TextStep::List(p.annotation));
                            pending.push(TextStep::Punctuation('('));
                            pending.push(TextStep::List(p.base));
                        }
                    }
                }
                Node::Xref(x) => {
                    if let Some(xrefs) = degraded {
                        xref_text(node, x, xrefs, out);
                    }
                }
                other if omitted(other, form) => {}
                other => {
                    if let Some(children) = text_children(other, degraded.is_some()) {
                        if !tail.is_empty() {
                            pending.push(TextStep::List(tail));
                        }
                        rest = children;
                    }
                }
            }
        }
        match pending.pop() {
            Some(TextStep::List(list)) => rest = list,
            Some(TextStep::Punctuation(ch)) => out.push(ch),
            None => break,
        }
    }
}

/// The mark that a footnote reference leaves in the inline forms; true when it wrote one.
fn note_mark(n: &Node, form: Form<'_>, out: &mut String) -> bool {
    let Node::FootnoteRef(r) = n else {
        return false;
    };
    if form.is_inline() {
        out.push_str("[^");
        out.push_str(r.key);
        out.push(']');
    }
    form.is_inline()
}

/// Whether `n` gives no text; the inline forms keep that of a note and an index entry.
fn omitted(n: &Node, form: Form<'_>) -> bool {
    match n {
        Node::InlineFootnote(_) => !form.is_inline(),
        Node::InlineExtension(e) => e.name == "index" && !form.is_inline(),
        Node::FootnoteRef(_)
        | Node::RawInline(_)
        | Node::CriticComment(_)
        | Node::Comment(_)
        | Node::CitationGroup(_) => true,
        _ => false,
    }
}

/// The children that [`node_text`] reads: a degraded block shows the fallback, a slug or a label does not.
fn text_children<'r, 'a>(node: &'r Node<'a>, degraded: bool) -> Option<&'r [Node<'a>]> {
    if degraded {
        shown_children(node)
    } else {
        node.children()
    }
}

/// C2-X-032, C2-H-165: a qualified inline extension degrades to the text of its fallback.
pub(crate) fn shown_children<'r, 'a>(node: &'r Node<'a>) -> Option<&'r [Node<'a>]> {
    match node {
        Node::InlineExtension(e) if e.name.contains('.') => {
            e.fallback.as_deref().or(node.children())
        }
        _ => node.children(),
    }
}

/// An unresolved cross-reference keeps its spelling; a resolved one writes its target's text.
pub fn xref_text(n: &Node, x: &crate::ast::Xref, xrefs: &dyn XrefText, out: &mut String) {
    if let Some(href) = x.href {
        xrefs.resolved_text(n, x, href, out);
    } else {
        out.push_str("</#");
        out.push_str(x.key);
        out.push('>');
    }
}

/// Contribute a single label leaf while preserving run boundaries for source lint.
pub(crate) fn label_leaf(node: &Node<'_>, out: &mut String) -> bool {
    leaf_text(node, Symbols::Nothing, None, true, out, None)
}

/// The nodes that give a fixed text; true when `n` was one of them.
fn leaf_text(
    n: &Node,
    symbols: Symbols<'_>,
    quotes: Option<&QuoteGlyphs>,
    smart: bool,
    out: &mut String,
    degraded: Option<&dyn XrefText>,
) -> bool {
    match n {
        _ if leaf_text_simple(n, quotes, smart, out, degraded) => return true,
        Node::Mention(m) => {
            out.push('@');
            out.push_str(m.target);
        }
        Node::Tag(t) => {
            out.push('#');
            out.push_str(t.name);
        }
        Node::CaptionNumber(c) => {
            if let Some(n) = c.n {
                out.push_str(&n.to_string());
            }
        }
        // C2-H-165 retains these leaves inside a degraded block, unlike heading text.
        Node::RawInline(raw) if degraded.is_some() => out.push_str(raw.value),
        Node::Symbol(s) if degraded.is_some() => {
            out.push(':');
            out.push_str(s.name);
            out.push(':');
        }
        Node::Symbol(s) => {
            if let Symbols::Written(map) = symbols {
                symbol_text(map, s.name, out);
            }
        }
        _ => return false,
    }
    true
}

fn smart_text(
    s: &crate::ast::SmartPunctuation<'_>,
    quotes: Option<&QuoteGlyphs>,
    smart: bool,
    out: &mut String,
) {
    // A caller asking for glyphs keeps them for ids and reference lookup.
    if !smart {
        out.push_str(s.glyph);
    } else if quotes.is_some() {
        out.push_str(quote_glyph(s.kind, s.glyph, quotes));
    } else {
        TEXT_QUOTES.with(|t| out.push_str(quote_glyph(s.kind, s.glyph, t.borrow().as_ref())));
    }
}

fn leaf_text_simple(
    n: &Node,
    quotes: Option<&QuoteGlyphs>,
    smart: bool,
    out: &mut String,
    degraded: Option<&dyn XrefText>,
) -> bool {
    match n {
        Node::Text(t) => out.push_str(t.value),
        Node::Code(t) => out.push_str(t.value),
        Node::LiteralInline(t) => out.push_str(t.value),
        Node::Math(t) => out.push_str(t.value),
        Node::NonBreakingSpace(_) => out.push('\u{a0}'),
        Node::SoftBreak(_) | Node::HardBreak(_) => out.push(' '),
        // C2-H-165: degraded smart punctuation is its source with smart typography off (carve#7177).
        Node::SmartPunctuation(s) if !smart => out.push_str(s.source),
        Node::SmartPunctuation(s) => smart_text(s, quotes, smart, out),
        Node::Image(i) => {
            if degraded.is_some() {
                out.push_str("[img: ");
                out.push_str(i.alt.unwrap_or(""));
                out.push(']');
            } else {
                out.push_str(i.alt.unwrap_or(""));
            }
        }
        Node::Autolink(a) => out.push_str(a.text.unwrap_or(a.href)),
        Node::Abbreviation(a) => out.push_str(a.key),
        _ => return false,
    }
    true
}

/// The text a symbol is written as (C2-H-101).
pub fn symbol_text(map: &BTreeMap<String, String>, name: &str, out: &mut String) {
    if let Some(v) = map.get(name) {
        out.push_str(v);
    } else {
        out.push(':');
        out.push_str(name);
        out.push(':');
    }
}
