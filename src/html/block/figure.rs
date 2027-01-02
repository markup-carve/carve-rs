//! Figures, figure groups and captions (C2-H-062 to C2-H-066).

use super::walk::{CaptionTag, Step};
use super::{Attrs, Node, Renderer, caption_of, extension_options, line_options, visible};

impl<'r, 'a> Renderer<'r, 'a> {
    /// C2-H-062 to C2-H-064.
    pub(super) fn figure(&mut self, n: &'r Node<'a>, depth: usize, panel: bool) {
        let Some(c) = caption_of(n) else {
            return;
        };
        let lang = match n {
            Node::Paragraph(p) => p.lang,
            Node::CodeBlock(c) => c.lang,
            Node::BlockQuote(q) => q.lang,
            Node::BlockExtension(e) => e.lang,
            _ => None,
        };
        // C2-X-082: only a successful renderer consumes image options.
        let rendered = self.captioned_extension_html(n, depth + 1);
        // C2-H-205: the entry of the extension stands before the ones of its attributes.
        let f = self.filter_of(n);
        let (classes, keys) = match (n, n.attrs()) {
            (Node::BlockExtension(_), Some(a)) if rendered.is_some() => extension_options(a, false),
            (Node::CodeBlock(_) | Node::BlockExtension(_), Some(a)) => line_options(a, false),
            _ => (Vec::new(), Vec::new()),
        };
        let outer = n.attrs().map(|a| Attrs {
            id: a.id,
            classes: &classes,
            key_values: &keys,
        });
        let attrs = match n {
            Node::CodeBlock(_) | Node::BlockExtension(_) => {
                outer.as_ref().filter(|a| !a.is_empty())
            }
            _ => n.attrs(),
        };
        let mut el = self.el(attrs, lang, n);
        if panel {
            el.base.push("carve-figure-panel".into());
        }
        let open = format!("<figure{}>", el.write(f));
        self.line(depth, &open);
        self.caption_inner = Some(crate::resolve::order::addr(n));
        self.steps.push(Step::Line("</figure>", depth));
        self.steps.push(Step::FigureCaption(c, depth + 1));
        if let Some(html) = rendered {
            self.line(depth + 1, &html);
        } else if matches!(n, Node::BlockExtension(_)) {
            self.captioned_fallback(n, depth + 1);
        } else if matches!(n, Node::Paragraph(_)) {
            self.line_with(depth + 1, |r, out| r.paragraph_into(n, false, out));
        } else {
            self.block_inner(n, depth + 1);
        }
    }

    pub(super) fn figure_group(&mut self, n: &'r Node<'a>, depth: usize) {
        let Node::FigureGroup(g) = n else { return };
        let mut el = self.el(g.attrs, g.lang, n);
        el.base.push("carve-figure-group".into());
        let open = format!("<figure{}>", el.write(self.filter_of(n)));
        self.line(depth, &open);
        let any = g.children.iter().any(visible) || g.caption.is_some();
        self.steps.push(Step::GroupEnd { empty: !any, depth });
        if let Some(c) = &g.caption {
            self.steps.push(Step::GroupCaption(c, depth + 1));
        }
        self.steps.push(Step::Panels(g.children, depth + 1));
    }

    pub(super) fn panels(&mut self, nodes: &'r [Node<'a>], depth: usize) {
        self.siblings(
            nodes,
            |r, c| r.panel(c, depth),
            |rest| Step::Panels(rest, depth),
        );
    }

    fn panel(&mut self, c: &'r Node<'a>, depth: usize) {
        if !crate::resolve::order::is_panel(c) || !self.profile_allows(c, true) {
            self.open_block(c, depth);
        } else if matches!(c, Node::Table(_)) {
            let mut panel = self.el(None, None, c);
            panel.base.push("carve-figure-panel".into());
            self.line(depth, &format!("<figure{}>", panel.write(self.filter())));
            self.steps.push(Step::Line("</figure>", depth));
            self.table(c, depth + 1);
        } else {
            self.figure(c, depth, true);
        }
    }

    /// C2-H-065: one paragraph is written bare inside the caption element.
    pub(in crate::html) fn caption(&mut self, c: &'r Node<'a>, tag: CaptionTag, depth: usize) {
        let Node::Caption(cap) = c else { return };
        let mut vis = cap.children.iter().filter(|x| visible(x));
        if let (Some(p @ Node::Paragraph(_)), None) = (vis.next(), vis.next()) {
            let s = self.paragraph(p, true).unwrap_or_default();
            self.line(depth, &format!("{}{s}{}", tag.open(), tag.close()));
            return;
        }
        self.line(depth, tag.open());
        self.steps.push(Step::Line(tag.close(), depth));
        self.steps.push(Step::Blocks(cap.children, depth + 1));
    }
}
