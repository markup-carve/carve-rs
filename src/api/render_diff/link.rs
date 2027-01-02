//! A changed link: its text holds no anchor (C2-H-081), and its note marks stand behind it (C2-H-088).

use super::{Diff, Error, Kind, Source, Tree, Value, children, inside, kind, marker};
use crate::resolve::fragment::Facts;
use serde_json::json;

/// Each note mark ends so (C2-H-088).
const MARK_END: &str = "</sup></a>";

/// The HTML of one inline node, and the note marks that the ordinary render moves behind the link around it.
pub(super) struct InlineHtml {
    pub(super) html: String,
    pub(super) notes: String,
}

/// The note marks of a changed link in source order.
#[derive(Default)]
pub(super) struct LinkNotes {
    out: String,
    removed: String,
    added: String,
}

impl LinkNotes {
    fn add(&mut self, kind: Kind, html: &str) {
        match kind {
            _ if html.is_empty() => {}
            Kind::Old => self.removed.push_str(html),
            Kind::New => self.added.push_str(html),
            Kind::Same | Kind::Pair => {
                self.flush();
                self.out.push_str(html);
            }
        }
    }

    /// C2-H-221: between two retained marks, one run of deletions, then one of insertions.
    fn flush(&mut self) {
        self.out.push_str(&marker(Kind::Old, &self.removed));
        self.out.push_str(&marker(Kind::New, &self.added));
        self.removed.clear();
        self.added.clear();
    }

    fn into_html(mut self) -> String {
        self.flush();
        self.out
    }
}

/// Two nodes that the diff compares with each other.
#[derive(Clone, Copy)]
pub(super) struct Pair<'a> {
    pub(super) old: &'a Value,
    pub(super) next: &'a Value,
}

/// Whether an encoded tree defines a note, in a block of its own or at its place. A text value escapes its quotes.
pub(super) fn has_notes(tree: &str) -> bool {
    [r#""type":"footnote""#, r#""type":"inline_footnote""#]
        .iter()
        .any(|note| tree.contains(note))
}

/// Splits a rendered carrier link into its text and the marks behind it.
fn split(carrier: &str) -> InlineHtml {
    let mut end = carrier.len();
    while let Some(head) = carrier[..end].strip_suffix(MARK_END) {
        match head.rfind("<a ") {
            Some(start) if start > 0 && head[start..].contains(" role=\"doc-noteref\"") => {
                end = start;
            }
            _ => break,
        }
    }
    let link = &carrier[..end];
    let text = link.find('>').map_or(0, |at| at + 1);
    InlineHtml {
        html: link[text..]
            .strip_suffix("</a>")
            .unwrap_or(&link[text..])
            .to_string(),
        notes: carrier[end..].to_string(),
    }
}

/// Without the blocks of a long description, which stand behind the paragraph (C2-H-080).
fn own_paragraph(html: &str) -> &str {
    html.find("</p>\n").map_or(html, |at| &html[..at + 4])
}

impl Diff<'_> {
    /// An inline node as it renders at its place: in the text of a changed link, inside a carrier link.
    pub(super) fn inline_html(&self, source: Source, node: &Value) -> Result<InlineHtml, Error> {
        // Text has one form, so it needs no carrier.
        let in_link = kind(node) != "text" && self.link_notes.borrow().is_some();
        if let Some(number) = self.side(source).number(node) {
            return Ok(InlineHtml {
                html: self.caption_number(source, number),
                notes: String::new(),
            });
        }
        let para = if in_link {
            json!({"type":"paragraph", "children": [{"type":"link", "href":"#", "children": [node]}]})
        } else {
            json!({"type":"paragraph", "children": [node]})
        };
        let html = self.fragment(source, &para)?;
        let html = inside(own_paragraph(&html));
        Ok(if in_link {
            split(html)
        } else {
            InlineHtml {
                html: html.to_string(),
                notes: String::new(),
            }
        })
    }

    /// C2-H-186: a live number keeps the carrier that the importer reads.
    fn caption_number(&self, source: Source, number: i64) -> String {
        if self.opts.roundtrip && !matches!(source, Source::Deleted) {
            format!("<span data-carve-caption-number>{number}</span>")
        } else {
            number.to_string()
        }
    }

    /// C2-H-130: the fragments no longer hold what the old side lost to the profile, so each node renders here once.
    pub(super) fn check_lost(&self, lost: &[Value]) -> Result<(), Error> {
        if !self.opts.strict_losses || lost.is_empty() {
            return Ok(());
        }
        let node = json!({ "type": "paragraph", "children": lost });
        let side = &self.old_side;
        let tree = Tree::trusted_view(side.base.around(node), None)?;
        Facts::scope(side.facts.as_ref(), side.internal_positions, || {
            self.old_host().render_tree(&tree, &self.old_options())
        })
        .map(drop)
    }

    pub(super) fn add_notes(&self, kind: Kind, notes: &str) {
        if let Some(marks) = self.link_notes.borrow_mut().as_mut() {
            marks.add(kind, notes);
        }
    }

    pub(super) fn marked_inline(&self, kind: Kind, node: &Value) -> Result<String, Error> {
        let source = if kind == Kind::Old {
            Source::Deleted
        } else {
            Source::Next
        };
        let inline = self.inline_html(source, node)?;
        self.add_notes(kind, &inline.notes);
        Ok(marker(kind, &inline.html))
    }

    pub(super) fn replaced_inline(&self, pair: Pair<'_>) -> Result<String, Error> {
        let before = self.marked_inline(Kind::Old, pair.old)?;
        Ok(before + &self.marked_inline(Kind::New, pair.next)?)
    }

    pub(super) fn paired_link(&self, pair: Pair<'_>) -> Result<String, Error> {
        let Pair { old: a, next: b } = pair;
        let outer = self.link_notes.take();
        let html = self.shell(pair)?;
        let nested = outer.is_some();
        self.link_notes.replace(outer);
        if !html.starts_with("<a ") {
            return self.plain_link(pair, &self.inline_fragment(Source::Next, b)?);
        }
        if nested {
            return self.inlines(children(a), children(b));
        }
        self.link_notes.replace(Some(LinkNotes::default()));
        let text = self.inlines(children(a), children(b));
        let notes = self.link_notes.take().unwrap_or_default().into_html();
        let open = html.find('>').map_or(0, |at| at + 1);
        Ok(format!("{}{}</a>{notes}", &html[..open], text?))
    }

    /// A link that writes no anchor: a refused one writes its text alone, an unresolved reference its source.
    fn plain_link(&self, pair: Pair<'_>, html: &str) -> Result<String, Error> {
        let Pair { old: a, next: b } = pair;
        let mut text = String::new();
        for child in children(b) {
            text.push_str(&self.inline_fragment(Source::Next, child)?);
        }
        if html == text {
            self.inlines(children(a), children(b))
        } else {
            self.replaced_inline(pair)
        }
    }
}
