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
    struct Restore(Option<QuoteGlyphs>, bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            let outer = self.0.take();
            TEXT_QUOTES.with(|t| *t.borrow_mut() = outer);
            TEXT_SMART.with(|t| *t.borrow_mut() = self.1);
        }
    }
    let outer = TEXT_QUOTES.with(|t| t.replace(if smart { quotes.cloned() } else { None }));
    let outer_smart = TEXT_SMART.with(|t| t.replace(smart));
    let _restore = Restore(outer, outer_smart);
    run()
}

/// Runs `run` with the selected quote glyphs while smart typography is on.
/// Kept for callers of the earlier render-text scope.
pub fn with_text_quotes<T>(quotes: Option<&QuoteGlyphs>, run: impl FnOnce() -> T) -> T {
    with_text_typography(true, quotes, run)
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
        node_text(n, symbols, quotes, smart, out, 0, false);
    }
}

/// Open and close double, open and close single quote, then the apostrophe
/// (C2-X-075, C2-I-105).
pub type QuoteGlyphs = [String; 5];

/// The four quote glyphs a host sets with its apostrophe, `’` when it gives
/// none (C2-X-075, C2-I-105).
#[must_use]
pub fn with_apostrophe(
    quotes: Option<&[String; 4]>,
    apostrophe: Option<&str>,
) -> Option<QuoteGlyphs> {
    let [a, b, c, d] = quotes?.clone();
    Some([a, b, c, d, apostrophe.unwrap_or("\u{2019}").to_string()])
}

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

/// C2-H-165: block degradation keeps an image's fallback spelling; with `smart` off smart punctuation is its
/// source (C2-H-078).
#[must_use]
pub fn text_of_degraded_block(nodes: &[Node], smart: bool) -> String {
    let mut s = String::new();
    for n in nodes {
        node_text(n, Symbols::Nothing, None, smart, &mut s, 0, true);
    }
    s
}

fn node_text(
    n: &Node,
    symbols: Symbols<'_>,
    quotes: Option<&QuoteGlyphs>,
    smart: bool,
    out: &mut String,
    depth: usize,
    image_spelling: bool,
) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    if leaf_text(n, symbols, quotes, smart, out, image_spelling) {
        return;
    }
    match n {
        Node::Ruby(r) => {
            for p in r.pairs.iter() {
                if let Node::RubyPair(p) = p {
                    children_text(p.base, symbols, quotes, smart, out, depth, image_spelling);
                    out.push('(');
                    children_text(
                        p.annotation,
                        symbols,
                        quotes,
                        smart,
                        out,
                        depth,
                        image_spelling,
                    );
                    out.push(')');
                }
            }
        }
        Node::InlineExtension(e) if e.name == "index" => {}
        Node::InlineExtension(e) => {
            children_text(
                e.children,
                symbols,
                quotes,
                smart,
                out,
                depth,
                image_spelling,
            );
        }
        Node::FootnoteRef(_)
        | Node::InlineFootnote(_)
        | Node::Xref(_)
        | Node::RawInline(_)
        | Node::CriticComment(_)
        | Node::Comment(_)
        | Node::CitationGroup(_) => {}
        other => {
            if let Some(c) = other.children() {
                children_text(c, symbols, quotes, smart, out, depth, image_spelling);
            }
        }
    }
}

fn children_text(
    nodes: &[Node],
    symbols: Symbols<'_>,
    quotes: Option<&QuoteGlyphs>,
    smart: bool,
    out: &mut String,
    depth: usize,
    image_spelling: bool,
) {
    for c in nodes {
        node_text(c, symbols, quotes, smart, out, depth + 1, image_spelling);
    }
}

/// The nodes that give a fixed text; true when `n` was one of them.
fn leaf_text(
    n: &Node,
    symbols: Symbols<'_>,
    quotes: Option<&QuoteGlyphs>,
    smart: bool,
    out: &mut String,
    image_spelling: bool,
) -> bool {
    match n {
        _ if leaf_text_simple(n, quotes, smart, out, image_spelling) => return true,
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
    image_spelling: bool,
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
            if image_spelling {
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

/// A canonical source spelling of inline content, for the heading match of
/// C2-I-084 on a tree without its source (gap HTML-002): delimiter pairs in
/// their bare form, code spans in one backtick, every other node as its plain
/// text.
pub fn source_text(nodes: &[Node], out: &mut String, depth: usize) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    for n in nodes {
        let mark = match n {
            Node::Strong(_) => "*",
            Node::Emphasis(_) => "/",
            Node::SmartPunctuation(s) => {
                out.push_str(s.source);
                continue;
            }
            Node::Code(c) => {
                out.push('`');
                out.push_str(c.value);
                out.push('`');
                continue;
            }
            _ => {
                node_text(n, Symbols::Nothing, None, true, out, depth, false);
                continue;
            }
        };
        out.push_str(mark);
        source_text(n.children().unwrap_or_default(), out, depth + 1);
        out.push_str(mark);
    }
}
