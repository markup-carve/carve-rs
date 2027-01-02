//! The footnote section (C2-H-089 to C2-H-094, C2-H-158, C2-H-169).

use super::Renderer;
use super::block::Step;
use super::attrs::El;
use super::esc;
use super::ext_output::{Enclosing, EnclosingGuard, ExtensionHook, SharedNotes};
use crate::ast::Node;
use crate::resolve::order::addr;
use std::fmt::Write as _;

impl<'r, 'a> Renderer<'r, 'a> {
    /// Share the document targets and the open link with every renderer callback.
    pub(super) fn share_enclosing<'h>(
        &mut self,
        hook: &'h dyn ExtensionHook,
        n: &Node<'_>,
    ) -> Option<EnclosingGuard<'h>> {
        let (in_link, in_abbr) = (self.in_link > 0, self.in_abbr > 0);
        if self.note_ids.is_empty() && !in_link && !in_abbr {
            return None;
        }
        let notes = if self.note_ids.is_empty() {
            self.shared_notes.clone()
        } else {
            let notes = self
                .shared_notes
                .get_or_insert_with(|| self.note_ids.as_slice().into());
            Some(notes.clone())
        };
        let enclosing = Enclosing {
            notes,
            in_link,
            in_abbr,
            mark: in_link.then(|| self.moved_note_mark(n)).flatten(),
        };
        Some(EnclosingGuard::new(hook, enclosing))
    }

    pub(super) fn inherit(&mut self, enclosing: Enclosing) {
        self.in_link = usize::from(enclosing.in_link);
        self.in_abbr = usize::from(enclosing.in_abbr);
        self.slot_mark = enclosing.mark;
        if let Some(notes) = enclosing.notes {
            self.inherit_notes(notes);
        }
    }

    fn inherit_notes(&mut self, notes: SharedNotes) {
        // Each resolved mark carries its document number. A fragment's
        // order would restart at one, and authored ids need not be unique.
        self.order.number.clear();
        // C2-H-089, C2-H-093: only the document places the endnotes.
        self.shown.clear();
        self.placing = None;
        self.shared_notes = Some(notes);
    }

    pub(super) fn note_target(&self, index: usize) -> Option<&String> {
        self.shared_notes
            .as_deref()
            .unwrap_or(&self.note_ids)
            .get(index)
    }

    /// C2-H-158, C2-H-169: the directive's blocks, then the section with its
    /// title and label.
    pub(super) fn placing_directive(&mut self, n: &'r Node<'a>, depth: usize) {
        let Node::Directive(d) = n else { return };
        self.steps.push(Step::Endnotes(n, depth));
        self.steps.push(Step::Blocks(d.children, depth));
    }

    pub(super) fn placed_endnotes(&mut self, n: &'r Node<'a>, depth: usize) {
        let Node::Directive(d) = n else { return };
        let id = self.adm_ids.get(&addr(n)).cloned();
        let first = self.title_lines(d.title.as_deref(), d.group_label, id.clone());
        self.footnote_section(depth, Some((first, id)));
    }

    /// The section at `depth`, with the title lines and id of a placing
    /// directive when one places it.
    pub(super) fn footnote_section(
        &mut self,
        depth: usize,
        head: Option<(Vec<String>, Option<String>)>,
    ) {
        let (first, id) = head.unwrap_or_default();
        let mut el = El::default();
        el.structural.push(("role", Some("doc-endnotes".into())));
        match id {
            Some(id) => el.generated.push(("aria-labelledby", Some(id.into()))),
            None => el
                .generated
                .push(("aria-label", Some(self.opts.label("endnotes").into()))),
        }
        let open = format!("<section{}>", el.write(self.filter()));
        self.line(depth, &open);
        for f in first {
            self.line(depth + 1, &f);
        }
        self.line(depth + 1, "<hr>");
        self.line(depth + 1, "<ol>");
        for i in 0..self.order.notes.len() {
            if self.shown.get(i) == Some(&true) {
                self.note(i, depth + 2);
            }
        }
        self.line(depth + 1, "</ol>");
        self.line(depth, "</section>");
    }

    fn note(&mut self, i: usize, depth: usize) {
        let Some(note) = self.order.notes.get(i) else {
            return;
        };
        let def = note.node;
        let back = self.backlinks(i);
        let mut el = El {
            id: Some(
                self.note_ids
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| format!("fn{}", i + 1))
                    .into(),
            ),
            id_first: true,
            ..El::default()
        };
        if self.opts.roundtrip {
            match def {
                Node::Footnote(f) => el
                    .carriers
                    .push(("data-carve-footnote-label", Some(f.key.into()))),
                _ => el.carriers.push(("data-carve-inline-footnote", None)),
            }
        }
        let f = self.filter();
        self.line_with(depth, |_, out| {
            out.push_str("<li");
            el.write_into(f, out);
            out.push('>');
            true
        });
        match def {
            Node::Footnote(f) => self.note_body(&*f.children, &back, depth + 1),
            Node::InlineFootnote(f) => {
                // C2-H-019, C2-H-090: content of only comments and breaks writes
                // nothing, a leading hard break included.
                let empty = f.children.iter().any(|n| matches!(n, Node::Comment(_)))
                    && f.children.iter().all(|n| {
                        matches!(
                            n,
                            Node::Comment(_) | Node::SoftBreak(_) | Node::HardBreak(_)
                        )
                    });
                self.line_with(depth + 1, |r, out| {
                    out.push_str("<p>");
                    if !empty {
                        r.leaf_into(f.children, out);
                    }
                    out.push_str(&back);
                    out.push_str("</p>");
                    true
                });
            }
            _ => {}
        }
        self.line(depth, "</li>");
    }

    /// C2-H-090, C2-H-091: every paragraph gets `<p>`; the backlinks join the
    /// last paragraph or stand in one of their own.
    fn note_body(&mut self, children: &'r [Node<'a>], back: &str, depth: usize) {
        // C2-H-165: a block outside the profile leaves paragraphs or nothing.
        // C2-H-054: a raw block in another format renders nothing.
        let renders = |c: &Node<'a>| match self.paragraphs(c) {
            Some(count) => count > 0,
            None => !matches!(c, Node::RawBlock(r) if r.format != "html"),
        };
        let last = children.iter().rposition(renders);
        let ends_in_paragraph = last.and_then(|i| children.get(i)).is_some_and(|c| {
            matches!(c, Node::Paragraph(p) if !self.bare_image(p))
                && crate::resolve::order::caption_of(c).is_none()
        });
        let mut last_from = self.out.len();
        for (i, c) in children.iter().enumerate() {
            if Some(i) == last {
                last_from = self.out.len();
            }
            if ends_in_paragraph && Some(i) == last {
                self.line_with(depth, |r, out| {
                    if !r.paragraph_into(c, false, out) {
                        return false;
                    }
                    if out.ends_with("</p>") {
                        out.truncate(out.len() - "</p>".len());
                    }
                    out.push_str(back);
                    out.push_str("</p>");
                    true
                });
            } else {
                self.block(c, depth);
            }
        }
        if !ends_in_paragraph {
            let last = last.and_then(|i| children.get(i));
            self.backlinks_behind(last, last_from, back, depth);
        }
    }

    /// The backlinks behind the block `last`, which `out` holds from `from`: in its last
    /// paragraph where it is written as paragraphs, an include that was not expanded
    /// (C2-H-133) or a block the profile degrades (C2-H-165), else in one of their own.
    fn backlinks_behind(&mut self, last: Option<&Node>, from: usize, back: &str, depth: usize) {
        let degraded = last.is_some_and(|c| matches!(c, Node::Include(_)) || self.degrades(c));
        let written = self.out.get(from..).unwrap_or_default();
        if degraded && written.ends_with("</p>") {
            self.out.truncate(self.out.len() - "</p>".len());
            self.out.push_str(back);
            self.out.push_str("</p>");
        } else {
            self.line(depth, &format!("<p>{back}</p>"));
        }
    }

    fn backlinks(&self, i: usize) -> String {
        let Some(note) = self.order.notes.get(i) else {
            return String::new();
        };
        let label = self.opts.label("footnoteBacklink");
        let many = note.refs.len() > 1;
        let mut out = String::new();
        for (k, r) in note.refs.iter().enumerate() {
            if k > 0 {
                out.push(' ');
            }
            out.push_str("<a href=\"#");
            super::attrs::write_escaped(
                &self.opts.id_prefix,
                "id",
                self.mark_ids.get(&addr(r)).map_or("", String::as_str),
                None,
                &mut out,
            );
            out.push_str("\" role=\"doc-backlink\" aria-label=\"");
            esc::attr(label, &mut out);
            if many {
                let _ = write!(out, " {}\">\u{21a9}<sup>{}</sup></a>", k + 1, k + 1);
            } else {
                out.push_str("\">\u{21a9}</a>");
            }
        }
        out
    }
}
