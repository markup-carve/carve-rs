//! Block elements (C2-H-005 to C2-H-071, C2-H-133, C2-H-142, C2-H-154 to
//! C2-H-158).

mod captioned;
mod extension;
mod figure;
mod image_run;
mod list;
mod output;
mod walk;

use super::Renderer;
use super::attrs::El;
use super::esc;
use crate::ast::{self, Attrs, ListSpacing, Node, ParagraphRole};
use crate::resolve::order::{addr, caption_of, captioned_fence};
use crate::tables::TASK_STATES;
use std::borrow::Cow;
pub(super) use output::{Around, OpenOutput};
pub(super) use walk::{CaptionTag, Step};

/// True when a block writes something (C2-H-008, C2-H-019, C2-H-070, C2-H-071).
pub(super) fn visible(n: &Node) -> bool {
    match n {
        Node::Comment(_)
        | Node::Frontmatter(_)
        | Node::LinkReferenceDefinition(_)
        | Node::AbbreviationDef(_)
        | Node::Footnote(_)
        | Node::SnippetDefinition(_)
        | Node::CitationDefinition(_) => false,
        Node::Paragraph(p) => !comments_only(p.children),
        _ => true,
    }
}

/// A node list that holds only comments and omitted breaks (C2-H-019).
pub(super) fn comments_only(nodes: &[Node]) -> bool {
    comments_only_with_critic(nodes, false)
}

pub(super) fn comments_only_with_critic(nodes: &[Node], critic: bool) -> bool {
    let comment =
        |n: &Node| matches!(n, Node::Comment(_)) || (critic && matches!(n, Node::CriticComment(_)));
    // C2-H-019: a paragraph with no comment, as one hard break, is written.
    nodes.iter().any(comment)
        && nodes.iter().all(|n| match n {
            Node::Comment(_) | Node::SoftBreak(_) | Node::HardBreak(_) => true,
            Node::CriticComment(_) => critic,
            _ => false,
        })
        && hard_breaks_dropped(nodes, &comment)
}

/// C2-H-069, C2-H-019: every hard break is one a comment-only line takes
/// with it: the break behind it, or the break before it at the end.
fn hard_breaks_dropped(nodes: &[Node], comment: &dyn Fn(&Node) -> bool) -> bool {
    let mut lines: Vec<(bool, Option<bool>)> = Vec::new();
    let mut has_comment = false;
    for n in nodes {
        match n {
            Node::SoftBreak(_) | Node::HardBreak(_) => {
                lines.push((has_comment, Some(matches!(n, Node::HardBreak(_)))));
                has_comment = false;
            }
            _ => has_comment |= comment(n),
        }
    }
    lines.push((has_comment, None));
    let last = lines.len() - 1;
    (0..last).all(|i| {
        let hard = lines.get(i).and_then(|l| l.1) == Some(true);
        let behind = lines.get(i).is_some_and(|l| l.0);
        let before_last = i + 1 == last && lines.get(last).is_some_and(|l| l.0);
        !hard || behind || before_last
    })
}

fn has_attrs(attrs: Option<&Attrs<'_>>, lang: Option<&str>) -> bool {
    attrs.is_some_and(|a| !a.is_empty()) || lang.is_some()
}

impl<'r, 'a> Renderer<'r, 'a> {
    /// Writes the start of one block at `depth`, or all of it where it holds no blocks.
    pub(super) fn open_block(&mut self, n: &'r Node<'a>, depth: usize) {
        // C2-H-178: an abbreviation definition is never degraded nor reported.
        if matches!(n, Node::AbbreviationDef(_)) {
            return;
        }
        // C2-H-214: a snippet definition renders nothing; outside the profile
        // it is still reported (C2-H-163, carve#6876).
        if matches!(n, Node::SnippetDefinition(_)) {
            if !self.profile_allows(n, true) {
                self.profile_loss(n, true);
            }
            return;
        }
        // C2-H-116: no element takes the attributes of a footnote.
        if matches!(n, Node::Footnote(_)) {
            self.carrier_losses_of(n);
        }
        let base = self.steps.len();
        let mut levels = 0;
        if super::profile::captioned(n) {
            if self.figure_outside() {
                self.degrade_captioned(n, depth);
            } else {
                self.figure(n, depth, false);
            }
        } else if matches!(n, Node::Paragraph(_)) {
            self.line_with(depth, |r, out| r.paragraph_into(n, false, out));
        } else if self.profile_allows(n, true) {
            levels = usize::from(super::profile::profile_container(n));
            self.profile_depth += levels;
            self.block_inner(n, depth);
        } else {
            self.degrade_block(n, depth);
            return;
        }
        self.after(base, Step::Leave { levels, depth });
    }

    fn block_inner(&mut self, n: &'r Node<'a>, depth: usize) {
        match n {
            Node::Paragraph(_) => {
                self.line_with(depth, |r, out| r.paragraph_into(n, false, out));
            }
            Node::Heading(_) => self.heading(n, depth, true),
            Node::List(_) => self.list(n, depth),
            Node::DefinitionList(_) => self.definition_list(n, depth),
            Node::BlockQuote(q) => self.quote(n, &*q.children, depth),
            Node::Div(_) | Node::Admonition(_) | Node::Directive(_) => self.div_like(n, depth),
            Node::LineBlock(_) => self.line_block(n, depth),
            Node::CodeBlock(_) => self.code_block_with(n, depth, None, None),
            Node::RawBlock(_) => self.raw_block(n, depth),
            _ => self.block_inner_other(n, depth),
        }
    }

    fn block_inner_other(&mut self, n: &'r Node<'a>, depth: usize) {
        match n {
            Node::ThematicBreak(t) => {
                let el = self.el(t.attrs, t.lang, n);
                let s = format!("<hr{}>", el.write(self.filter_of(n)));
                self.line(depth, &s);
            }
            Node::Table(_) => self.table(n, depth),
            Node::FigureGroup(_) => self.figure_group(n, depth),
            Node::LeafExtension(x) => {
                let mut el = self.el(x.attrs, x.lang, n);
                el.base.push(format!("ext-{}", x.name));
                let mut s = format!("<div{}>", el.write(self.filter_of(n)));
                self.inlines(x.children, &mut s);
                s.push_str("</div>");
                self.line(depth, &s);
            }
            // C2-N-072: an include's own attributes are not written.
            Node::Include(i) => {
                let s = format!(
                    "<p{}>{}</p>",
                    self.el(None, None, n).write(self.filter()),
                    esc::text_str(&include_text(i))
                );
                self.report_include(i);
                self.line(depth, &s);
                if let Some(caption) = i.caption.as_deref().filter(|_| i.children.is_none()) {
                    self.degraded_caption(caption, depth);
                }
            }
            Node::Section(s) => {
                let el = self.el(s.attrs, s.lang, n);
                let open = format!("<section{}>", el.write(self.filter_of(n)));
                self.container(&open, "</section>", Vec::new(), &*s.children, depth);
            }
            Node::BlockExtension(e) => self.extension_block(n, e, depth),
            _ => {}
        }
    }

    /// True when the element of `n` writes no attribute: `el` would be bare.
    pub(super) fn bare_el(&self, attrs: Option<&Attrs>, lang: Option<&str>, n: &Node) -> bool {
        attrs.is_none() && lang.is_none() && !self.opts.source_lines && n.dir().is_none()
    }

    /// The element of a block: its attributes, language and source line.
    pub(super) fn el<'b>(
        &self,
        attrs: Option<&'b Attrs>,
        lang: Option<&'b str>,
        n: &'b Node<'a>,
    ) -> El<'b> {
        let mut el = if self.caption_inner == Some(crate::resolve::order::addr(n)) {
            El::new(None, None)
        } else {
            El::new(attrs, lang)
        };
        if self.caption_inner != Some(crate::resolve::order::addr(n)) {
            el.dir = n.dir();
        }
        if self.opts.source_lines {
            el.source_line = if self.caption_inner == Some(crate::resolve::order::addr(n)) {
                self.caption_inner_line(n)
            } else {
                n.pos().map(|p| p.start_line)
            };
        }
        el
    }

    /// C2-H-062: the inner block starts after its attribute and comment lines.
    fn caption_inner_line(&self, n: &Node) -> Option<u32> {
        let pos = n.pos()?;
        let skipped = self
            .src_of(n)
            .and_then(|source| source.slice(*pos))
            .map_or(0, |text| {
                text.lines()
                    .take_while(|line| {
                        let trimmed = line.trim_start_matches([' ', '\t']);
                        trimmed.starts_with('{') || trimmed.starts_with("%%")
                    })
                    .count()
            });
        Some(
            pos.start_line
                .saturating_add(u32::try_from(skipped).unwrap_or(u32::MAX)),
        )
    }

    /// The line of a paragraph, bare or wrapped; `None` when it writes nothing.
    /// A paragraph counts one nesting level (C2-H-166) wherever its container
    /// writes it; outside the profile it is its plain text (C2-H-165).
    pub(super) fn paragraph(&mut self, n: &'r Node<'a>, bare: bool) -> Option<String> {
        let mut s = String::new();
        self.paragraph_into(n, bare, &mut s).then_some(s)
    }

    /// `paragraph`, appended to `out`; false when it writes nothing.
    pub(super) fn paragraph_into(&mut self, n: &'r Node<'a>, bare: bool, out: &mut String) -> bool {
        let Node::Paragraph(p) = n else { return false };
        if !self.profile_allows(n, true) {
            if self.only_comments(p.children) {
                self.report_empty_paragraph(n);
                return false;
            }
            self.profile_loss(n, true);
            let t = esc::text_str(&crate::resolve::plain::text_of(&*p.children));
            if t.is_empty() {
                return false;
            }
            if bare {
                out.push_str(&t);
            } else {
                out.push_str("<p>");
                out.push_str(&t);
                out.push_str("</p>");
            }
            return true;
        }
        self.paragraph_inner(n, bare, out)
    }

    fn paragraph_inner(&mut self, n: &'r Node<'a>, bare: bool, out: &mut String) -> bool {
        let Node::Paragraph(p) = n else { return false };
        if self.only_comments(p.children) {
            self.report_empty_paragraph(n);
            return false;
        }
        if self.empty_after_degrade(p.children) {
            self.profile_loss(n, true);
            return false;
        }
        if p.role == Some(ParagraphRole::Image) && self.image_block_bare(p.children) {
            if has_attrs(p.attrs, p.lang)
                && self.caption_inner != Some(crate::resolve::order::addr(n))
            {
                for child in p.children.iter() {
                    if let Node::Image(image) = child {
                        self.image(child, image, Some(n), out);
                    }
                }
            } else {
                self.leaf_into(p.children, out);
            }
            return true;
        }
        let snippet = self.snippet_tail(n);
        if self.bare_p(p, n, snippet.as_ref()) {
            if !bare {
                out.push_str("<p>");
            }
            self.leaf_into(&*p.children, out);
            if !bare {
                out.push_str("</p>");
            }
            return true;
        }
        let mut el = self.el(p.attrs, p.lang, n);
        if bare && Self::plain_leaf(p, snippet.as_ref()) {
            self.leaf_into(p.children, out);
            return true;
        }
        el.snippet = snippet;
        el.align_style = true;
        out.push_str("<p");
        el.write_into(self.filter_of(n), out);
        out.push('>');
        self.leaf_into(&*p.children, out);
        out.push_str("</p>");
        true
    }

    /// A `<p>` with no attribute, no source line and no snippet carriers.
    fn bare_p(&self, p: &ast::Paragraph, n: &Node, snippet: Option<&String>) -> bool {
        snippet.is_none() && self.bare_el(p.attrs, p.lang, n)
    }

    /// A paragraph whose content stands bare: no attributes and no snippet carriers.
    fn plain_leaf(p: &ast::Paragraph, snippet: Option<&String>) -> bool {
        !has_attrs(p.attrs, p.lang) && snippet.is_none()
    }

    /// A paragraph written as a bare `<img>` (C2-H-020).
    pub(super) fn bare_image(&self, p: &ast::Paragraph) -> bool {
        p.role == Some(ParagraphRole::Image) && self.image_block_bare(p.children)
    }

    /// C2-H-018: a paragraph C2-H-034 or C2-H-040 writes bare keeps its `<p>`
    /// where the bare form would not import as that one paragraph: an
    /// image-only run splits (C2-M-013), and a following bare block image
    /// joins the run (C2-M-012).
    fn bare_reads_back(&self, p: &ast::Paragraph, next: Option<&Node>) -> bool {
        if let Some(n @ Node::Paragraph(x)) = next
            && crate::resolve::order::caption_of(n).is_none()
            && self.bare_image(x)
        {
            return false;
        }
        !self.is_image_run(p.children)
    }

    fn lead_bare(&self, first: &Node, next: Option<&Node>, tight: bool) -> bool {
        tight && matches!(first, Node::Paragraph(p) if self.bare_reads_back(p, next))
    }

    /// C2-H-020: a block image is written without `<p>` unless it renders as
    /// the text of an unresolved reference.
    fn image_block_bare(&self, children: &[Node]) -> bool {
        children.iter().all(|c| match c {
            Node::Image(i) => i.src.is_some() || i.key.is_none(),
            Node::Comment(_) | Node::SoftBreak(_) => true,
            _ => false,
        }) && self.profile_allows_type("image", false)
    }

    /// C2-H-021, C2-H-027, C2-H-028. `own_id` is false for a heading that
    /// opened a section, whose id stands on the section.
    pub(super) fn heading(&mut self, n: &'r Node<'a>, depth: usize, own_id: bool) {
        let Node::Heading(h) = n else { return };
        let mut el = self.el(h.attrs, h.lang, n);
        el.align_style = true;
        el.id = if own_id {
            super::heading_id(n).map(Cow::Borrowed)
        } else {
            None
        };
        if own_id {
            self.id_carriers(n, &mut el);
        }
        self.source_level(n, &mut el);
        let tag = match h.level {
            1 => "h1",
            2 => "h2",
            3 => "h3",
            4 => "h4",
            5 => "h5",
            6 => "h6",
            _ => {
                // C2-H-208: the source level stands before `role` and `aria-level`.
                let after = if el
                    .carriers
                    .iter()
                    .any(|(k, _)| *k == "data-carve-source-level")
                {
                    &mut el.carriers
                } else {
                    &mut el.structural
                };
                after.push(("role", Some("heading".into())));
                after.push(("aria-level", Some(h.level.to_string().into())));
                "div"
            }
        };
        let f = self.filter_of(n);
        self.line_with(depth, |r, out| {
            out.push('<');
            out.push_str(tag);
            el.write_into(f, out);
            out.push('>');
            r.leaf_into(h.children, out);
            out.push_str("</");
            out.push_str(tag);
            out.push('>');
            true
        });
    }

    /// Opens `open`, writes `first` lines and the blocks one level deeper,
    /// closes with `close`; an empty body keeps one empty line (C2-H-008).
    pub(super) fn container(
        &mut self,
        open: &str,
        close: &'static str,
        first: Vec<String>,
        children: &'r [Node<'a>],
        depth: usize,
    ) {
        self.line(depth, open);
        self.container_children(close, first, children, depth);
    }

    fn container_children(
        &mut self,
        line: &'static str,
        first: Vec<String>,
        children: &'r [Node<'a>],
        depth: usize,
    ) {
        let body = self.out.len();
        for f in first {
            self.line(depth + 1, &f);
        }
        self.steps.push(Step::Close { line, body, depth });
        self.steps.push(Step::Blocks(children, depth + 1));
    }

    /// C2-H-006, C2-H-041.
    fn quote(&mut self, n: &'r Node<'a>, children: &'r [Node<'a>], depth: usize) {
        let Node::BlockQuote(q) = n else { return };
        let el = self.el(q.attrs, q.lang, n);
        let open = format!("<blockquote{}>", el.write(self.filter_of(n)));
        // C2-H-054: a raw block of another format writes nothing, so it is no visible child.
        let mut vis = children
            .iter()
            .map(|c| (c, self.paragraphs(c)))
            .filter(|(c, paragraphs)| *paragraphs != Some(0) && !self.dropped_raw(c));
        if let (Some((only, paragraphs)), None) = (vis.next(), vis.next()) {
            // Dropped raw blocks still report `raw-format-dropped`, in source order.
            let at = children.iter().position(|c| std::ptr::eq(c, only));
            let (head, tail) = children.split_at(at.unwrap_or(children.len()));
            let saved = self.loss_mark();
            self.report_unwritten(head, depth);
            if let Some(line) = self.compact_quote(&open, only, paragraphs) {
                self.report_unwritten(tail.get(1..).unwrap_or_default(), depth);
                self.line(depth, &line);
                return;
            }
            self.rewind_losses(saved);
        }
        self.container(&open, "</blockquote>", Vec::new(), children, depth);
    }

    /// True for a raw block this render drops without output (C2-H-054).
    fn dropped_raw(&self, n: &Node) -> bool {
        matches!(n, Node::RawBlock(r) if r.format != "html") && self.profile_allows(n, true)
    }

    /// The losses of children that write nothing, in source order (C2-H-205).
    fn report_unwritten(&mut self, nodes: &'r [Node<'a>], depth: usize) {
        for c in nodes {
            self.report_suppressed(std::slice::from_ref(c));
            // Not `block`: that would flush queued long descriptions before the quote line.
            if self.dropped_raw(c) {
                self.raw_block(c, depth);
            }
        }
    }

    /// The one-line form of a quote whose only visible child is `only` (C2-H-006).
    fn compact_quote(
        &mut self,
        open: &str,
        only: &'r Node<'a>,
        paragraphs: Option<usize>,
    ) -> Option<String> {
        // C2-H-165 with C2-H-006: a block a profile degrades is a paragraph, and so is its caption.
        if paragraphs == Some(1) {
            self.profile_loss(only, true);
            let p = self.degraded_written(only).unwrap_or_default().concat();
            return Some(format!("{open}<p>{p}</p></blockquote>"));
        }
        if crate::resolve::order::caption_of(only).is_some() {
            return None;
        }
        match only {
            // A display math paragraph is a paragraph here; a bare image is not.
            Node::Paragraph(p) if !self.bare_image(p) => self
                .paragraph(only, false)
                .map(|s| format!("{open}{s}</blockquote>")),
            Node::Include(i) if i.caption.is_none() => {
                self.report_include(i);
                let text = esc::text_str(&include_text(i));
                Some(format!("{open}<p>{text}</p></blockquote>"))
            }
            _ => None,
        }
    }

    /// Divs, admonitions and directives (C2-H-042, C2-H-154 to C2-H-158).
    fn div_like(&mut self, n: &'r Node<'a>, depth: usize) {
        if self.placing == Some(addr(n)) {
            self.placing_directive(n, depth);
            return;
        }
        let (attrs, lang, children, title, label) = div_parts(n);
        let mut el = self.el(attrs, lang, n);
        let (tag, close) = match n {
            Node::Admonition(a) => {
                el.base = vec!["admonition".into(), a.kind.as_str().into()];
                if !super::authored_name(attrs) {
                    match self.adm_ids.get(&addr(n)) {
                        Some(id) => el
                            .generated
                            .push(("aria-labelledby", Some(id.clone().into()))),
                        None if title.is_none() => {
                            let key = format!("admonition{}", capitalize(a.kind.as_str()));
                            el.generated
                                .push(("aria-label", Some(self.opts.label(&key).into())));
                        }
                        None => {}
                    }
                }
                ("aside", "</aside>")
            }
            Node::Directive(d) => {
                el.base = vec![d.kind.as_str().into()];
                ("div", "</div>")
            }
            _ => {
                el.align_style = true;
                // Gap G-027: as in the oracle, `data-source-line` counts as another attribute.
                let line = self.opts.source_lines && n.pos().is_some();
                if self.opts.roundtrip && attrs.is_none_or(only_reserved) && lang.is_none() && !line
                {
                    el.carriers.push(("data-carve-div", None));
                }
                ("div", "</div>")
            }
        };
        let open = format!("<{tag}{}>", el.write(self.filter_of(n)));
        let first = self.title_lines(title, label, self.adm_ids.get(&addr(n)).cloned());
        self.container(&open, close, first, children, depth);
    }

    /// The title and label paragraphs of a div (C2-H-154).
    pub(super) fn title_lines(
        &mut self,
        title: Option<&'r [Node<'a>]>,
        label: Option<&str>,
        id: Option<String>,
    ) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(t) = title {
            let inner = self.leaf(t);
            let id = id
                .map(|i| {
                    format!(
                        " id=\"{}\"",
                        super::attrs::escaped(&self.opts.id_prefix, "id", &i, None)
                    )
                })
                .unwrap_or_default();
            out.push(format!("<p class=\"admonition-title\"{id}>{inner}</p>"));
        }
        if let Some(l) = label {
            out.push(format!("<p class=\"div-label\">{}</p>", esc::text_str(l)));
        }
        out
    }

    /// C2-H-043, C2-H-136: one `<p>` per stanza.
    fn line_block(&mut self, n: &'r Node<'a>, depth: usize) {
        let Node::LineBlock(lb) = n else { return };
        let mut el = self.el(lb.attrs, lb.lang, n);
        el.align_style = true;
        el.trailing.push("line-block".into());
        if self.opts.roundtrip {
            el.carriers.push(("data-carve-line-block", None));
        }
        let open = format!("<div{}>", el.write(self.filter_of(n)));
        let mut stanzas: Vec<Vec<String>> = vec![Vec::new()];
        let mut previous_hard = false;
        for l in lb.children.iter() {
            let Node::Line(line) = l else { continue };
            if line.children.is_empty() {
                stanzas.push(Vec::new());
                previous_hard = false;
                continue;
            }
            let s = self.line_text(line.children);
            if let Some(last) = stanzas.last_mut() {
                if previous_hard
                    && let Some(previous) = last.last_mut()
                    && previous.ends_with("<br>\n")
                {
                    previous.truncate(previous.len() - 5);
                }
                last.push(s);
            }
            previous_hard = matches!(line.children.last(), Some(Node::HardBreak(_)));
        }
        let paras: Vec<String> = stanzas
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(|s| format!("<p>{}</p>", s.join("<br>\n")))
            .collect();
        self.line(depth, &open);
        if paras.is_empty() {
            self.blank();
        }
        for p in paras {
            self.line(depth + 1, &p);
        }
        self.line(depth, "</div>");
    }

    /// One line of a line block, its whitespace kept (C2-H-043).
    fn line_text(&mut self, children: &'r [Node<'a>]) -> String {
        // Comments and empty text write no column, so the first visible text still leads the line.
        let lead = matches!(
            children
                .iter()
                .find(|child| !matches!(child, Node::Comment(_))
                    && !matches!(child, Node::Text(text) if text.value.is_empty())),
            Some(Node::Text(_))
        );
        let outer = self.verse.replace(lead);
        let s = self.leaf(children);
        self.verse = outer;
        s
    }

    /// C2-H-047, C2-H-048.
    fn code_block_with(
        &mut self,
        n: &'r Node<'a>,
        depth: usize,
        inner: Option<&Attrs<'_>>,
        source_line: Option<u32>,
    ) {
        let Node::CodeBlock(c) = n else { return };
        let captioned = inner.is_some() || self.caption_inner == Some(addr(n));
        let (classes, keys) = match c.attrs {
            Some(a) if captioned => line_options(a, true),
            _ => (Vec::new(), Vec::new()),
        };
        let kept = Attrs {
            id: None,
            classes: &classes,
            key_values: &keys,
        };
        let kept = inner.or_else(|| (!kept.is_empty()).then_some(&kept));
        // The figure wrote the attributes of a captioned block.
        let f = if inner.is_some() {
            self.filter()
        } else {
            self.filter_of(n)
        };
        let mut el = self.el(c.attrs, c.lang, n);
        if self.opts.source_lines && source_line.is_some() {
            el.source_line = source_line;
        }
        if kept.is_some() {
            el.attrs = kept;
        }
        if let Some(t) = &c.title {
            el.structural
                .push(("title", Some(crate::resolve::plain::text_of(t).into())));
            el.authored_wins = &["title"];
        }
        if self.opts.roundtrip
            && let Some(l) = &c.group_label
        {
            el.carriers.push(("data-carve-label", Some((*l).into())));
        }
        let class = c
            .syntax
            .map(|s| format!(" class=\"language-{}\"", attr_str(s)))
            .unwrap_or_default();
        let s = format!(
            "<pre{}><code{class}>{}</code></pre>",
            el.write(f),
            esc::text_str(c.value)
        );
        // C2-H-206, C2-H-207: the host's HTML, unfiltered, or the default.
        let s = match &self.opts.code_block_renderer {
            Some(host) => {
                super::code_block_callback::render(host, c, &self.origin(), captioned, kept, &s)
                    .unwrap_or(s)
            }
            None => s,
        };
        self.line(depth, &s);
    }

    /// C2-H-050, C2-H-053, C2-H-054, C2-H-134.
    fn raw_block(&mut self, n: &'r Node<'a>, depth: usize) {
        let Node::RawBlock(r) = n else { return };
        if r.format != "html" {
            self.losses.push("raw-format-dropped");
            self.raw_losses.push(super::RawLoss {
                kind: "block",
                format: r.format.to_string(),
                pos: r.pos,
                file: self.file_of(r.pos.as_ref()),
                site: crate::resolve::order::addr(n),
                path: None,
            });
            return;
        }
        if self.opts.raw_html {
            let v = r.value.strip_suffix('\n').unwrap_or(r.value);
            self.line(0, v);
            return;
        }
        self.opts.note_escaped_raw_html();
        let f = self.filter_of(n);
        let s = format!(
            "<pre{}><code class=\"language-html\">{}</code></pre>",
            self.el(r.attrs, r.lang, n).write(f),
            esc::text_str(r.value)
        );
        self.line(depth, &s);
    }

}

/// C2-H-063, C2-H-211: the line options of a captioned code block, which
/// stay on its `<pre>` (`kept`), or the attributes left for the `<figure>`.
fn line_options<'x>(a: &Attrs<'x>, kept: bool) -> (Vec<&'x str>, Vec<(&'x str, &'x str)>) {
    let classes = a
        .classes
        .iter()
        .copied()
        .filter(|c| (*c == "line-numbers") == kept);
    let classes = if kept {
        classes.take(1).collect()
    } else {
        classes.collect()
    };
    let keys = a
        .key_values
        .iter()
        .copied()
        .filter(|(k, _)| matches!(*k, "data-line-start" | "data-highlight") == kept)
        .collect();
    (classes, keys)
}

/// A claimed fence leaves renderer-specific options on its output, not on the outer figure.
fn extension_options<'x>(a: &Attrs<'x>, kept: bool) -> (Vec<&'x str>, Vec<(&'x str, &'x str)>) {
    let classes = a
        .classes
        .iter()
        .copied()
        .filter(|class| (*class == "line-numbers") == kept)
        .collect();
    let keys = a
        .key_values
        .iter()
        .copied()
        .filter(|(key, _)| {
            let renderer_key = ["data-line-start", "data-highlight", "alt", "inline"]
                .iter()
                .any(|name| key.eq_ignore_ascii_case(name));
            renderer_key == kept
        })
        .collect();
    (classes, keys)
}

/// The parts of a div-like node.
type DivParts<'r, 'a> = (
    Option<&'a Attrs<'a>>,
    Option<&'a str>,
    &'r [Node<'a>],
    Option<&'r [Node<'a>]>,
    Option<&'a str>,
);

pub(super) fn div_parts<'r, 'a>(n: &'r Node<'a>) -> DivParts<'r, 'a> {
    match n {
        Node::Div(d) => (
            d.attrs,
            d.lang,
            &*d.children,
            d.title.as_deref(),
            d.group_label,
        ),
        Node::Admonition(d) => (
            d.attrs,
            d.lang,
            &*d.children,
            d.title.as_deref(),
            d.group_label,
        ),
        Node::Directive(d) => (
            d.attrs,
            d.lang,
            &*d.children,
            d.title.as_deref(),
            d.group_label,
        ),
        _ => (None, None, &[], None, None),
    }
}

/// A div that writes no attribute once the reserved names are dropped
/// (C2-H-114 `data-carve-div`, C2-H-116).
fn only_reserved(a: &Attrs) -> bool {
    a.id.is_none()
        && a.classes.is_empty()
        && a.key_values.iter().all(|(k, _)| {
            super::attrs::RESERVED
                .iter()
                .any(|r| r.eq_ignore_ascii_case(k))
        })
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

pub(super) fn attr_str(s: &str) -> String {
    let mut out = String::new();
    esc::attr(s, &mut out);
    out
}

/// The `type` of an ordered list style (C2-H-030, `ordered-styles.json`).
fn html_type(style: &str) -> Option<&'static str> {
    crate::tables::ORDERED_STYLES
        .iter()
        .find(|(s, _)| *s == style)
        .and_then(|(_, t)| *t)
}

/// The directive text of an unexpanded include (C2-H-133, C2-H-171).
pub(super) fn include_text(i: &ast::Include) -> String {
    let mut s = String::from("{{ ");
    s.push_str(&quoted_path(i.path));
    if let Some(sec) = &i.section {
        s.push_str(" #");
        s.push_str(sec);
    }
    if let Some(serde_json::Value::Object(opts)) = &i.options {
        let mut keys: Vec<(&String, &serde_json::Value)> = opts.iter().collect();
        keys.sort_by_key(|(k, _)| {
            crate::tables::INCLUDE_OPTIONS
                .iter()
                .find(|o| o.1 == k.as_str())
                .map_or(u64::MAX, |o| o.0)
        });
        for (k, v) in keys {
            s.push_str(" @");
            s.push_str(k);
            if let Some(v) = include_value(k, v) {
                s.push(':');
                s.push_str(&v);
            }
        }
    }
    if let Some(invalid) = i.invalid {
        for option in invalid {
            s.push(' ');
            s.push_str(option);
        }
    }
    s.push_str(" }}");
    s
}

fn quoted_path(p: &str) -> String {
    if p.chars()
        .any(|c| matches!(c, ' ' | '#' | '@' | '}' | '"' | '\u{201C}'))
    {
        format!("\"{}\"", p.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        p.to_string()
    }
}

fn include_value(key: &str, v: &serde_json::Value) -> Option<String> {
    let raw = match v {
        serde_json::Value::Bool(true) => return None,
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Array(a) if key == "cols" => {
            let names: Vec<String> = a
                .iter()
                .filter_map(|x| x.as_str())
                .map(|x| {
                    x.replace('\\', "\\\\")
                        .replace(',', "\\,")
                        .replace('"', "\\\"")
                })
                .collect();
            return Some(format!("\"{}\"", names.join(",")));
        }
        other => other.to_string(),
    };
    let stored_quotes =
        key == "cols" && raw.starts_with('"') && raw.ends_with('"') && raw.len() > 1;
    if !stored_quotes
        && (raw.chars().any(|c| matches!(c, ' ' | '\t' | '@' | '}'))
            || raw.starts_with(['"', '\'']))
    {
        return Some(format!(
            "\"{}\"",
            raw.replace('\\', "\\\\").replace('"', "\\\"")
        ));
    }
    Some(raw)
}
