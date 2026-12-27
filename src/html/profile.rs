//! Profiles (C2-H-129, C2-H-163 to C2-H-166) and the degraded forms.

use super::Renderer;
use super::block::visible;
use super::esc;
use super::inline::{LinePart, breaks_dropped};
use crate::ast::Node;
use crate::tables::ProfileRow;

pub(crate) struct ProfileLoss {
    pub site: usize,
    pub path: Option<String>,
    pub pos: Option<crate::ast::Pos>,
    pub construct: &'static str,
    pub nesting: bool,
    pub file: Option<String>,
}

impl<'r, 'a> Renderer<'r, 'a> {
    pub(super) fn profile_loss(&mut self, n: &Node, block: bool) {
        // C2-H-163: a captioned leaf the profile refuses is reported as its
        // figure; a block extension keeps its own type, as in carve-js.
        let leaf = matches!(
            n,
            Node::Paragraph(_) | Node::CodeBlock(_) | Node::BlockQuote(_)
        );
        let construct = if block && leaf && captioned(n) && self.figure_outside() {
            "figure"
        } else {
            n.type_name()
        };
        self.losses.push("profile-construct-degraded");
        self.profile_losses.push(ProfileLoss {
            site: crate::resolve::order::addr(n),
            path: None,
            pos: n.pos().copied(),
            construct,
            nesting: self.profile_allows_type(construct, block) && self.exceeds_bound(n),
            file: self.file_of(n.pos()),
        });
    }
    pub(super) fn only_comments(&self, nodes: &[Node]) -> bool {
        super::block::comments_only_with_critic(
            nodes,
            !self.profile_allows_type("critic_comment", false),
        )
    }

    /// Whether content that is not empty writes nothing: neither its nodes nor a break between them (C2-H-019).
    pub(super) fn empty_after_degrade(&self, nodes: &[Node]) -> bool {
        self.profile_row().is_some()
            && !nodes.is_empty()
            && nodes
                .iter()
                .map(|node| self.unwritten(node))
                .collect::<Option<Vec<_>>>()
                .is_some_and(breaks_dropped)
    }

    /// What `node` is to its line, `None` where it writes text or an element.
    fn unwritten(&self, node: &Node) -> Option<LinePart> {
        let allowed = self.profile_allows(node, false);
        match node {
            Node::Comment(_) => return Some(LinePart::Comment),
            Node::CriticComment(_) if !allowed => return Some(LinePart::Comment),
            Node::SoftBreak(_) | Node::HardBreak(_) if allowed => return Some(LinePart::Break),
            _ => {}
        }
        let (text, part) = match node {
            _ if !allowed => {
                let mut text = String::new();
                self.degrade_cx().inline_plain(node, &mut text);
                (text, LinePart::Gone)
            }
            Node::Link(link) if link.href.is_some_and(|href| self.refuses(href)) => {
                let xrefs = self.xref_labels();
                let text = crate::resolve::plain::text_of_degraded_link(link.children, true, &xrefs);
                (text, LinePart::Empty)
            }
            Node::Autolink(link) if self.refuses(link.href) => {
                let text = link.text.unwrap_or(link.href);
                return text.is_empty().then_some(LinePart::Empty);
            }
            _ => return None,
        };
        text.is_empty().then_some(part)
    }

    /// C2-H-019: whether `n` is a paragraph that writes nothing once the profile has degraded its content.
    fn emptied(&self, n: &Node) -> bool {
        matches!(n, Node::Paragraph(p) if !captioned(n)
            && self.profile_allows(n, true)
            && self.empty_after_degrade(p.children))
    }

    // C2-H-129, C2-H-165: a degraded node still reports when it leaves no text.
    pub(super) fn report_empty_paragraph(&mut self, n: &Node) {
        if !self.profile_allows(n, true) {
            self.profile_loss(n, true);
        } else if let Node::Paragraph(p) = n {
            self.report_comments(p.children);
        }
    }

    pub(super) fn report_comments(&mut self, children: &[Node]) {
        for child in children {
            if matches!(child, Node::CriticComment(_) | Node::Comment(_))
                && !self.profile_allows(child, false)
            {
                self.profile_loss(child, false);
            }
        }
    }

    // C2-H-165: containers omit empty degraded children, but still report them.
    pub(super) fn report_suppressed(&mut self, children: &'r [Node<'a>]) {
        // Without a profile row nothing is degraded, so nothing is reported.
        if self.profile.is_none() {
            return;
        }
        for child in children {
            if matches!(child, Node::Comment(_)) && !self.profile_allows(child, true) {
                self.profile_loss(child, true);
            }
            if matches!(child, Node::Paragraph(p) if self.only_comments(p.children)) {
                self.report_empty_paragraph(child);
            } else if self.emptied(child) {
                self.paragraph(child, true);
            } else if visible(child) && self.degraded(child).is_some_and(|paras| paras.is_empty()) {
                self.profile_loss(child, true);
            }
        }
    }

    fn profile_row(&self) -> Option<&'static ProfileRow> {
        self.profile
    }

    /// C2-H-163: the type on its axis, and the nesting bound of C2-H-166.
    pub(super) fn profile_allows(&self, n: &Node, block: bool) -> bool {
        let Some(row) = self.profile_row() else {
            return true;
        };
        if self.degrading > 0 {
            return false;
        }
        if self.exceeds_bound(n) {
            return false;
        }
        allows(row, n.type_name(), block)
    }

    /// Whether a node at the current level stands past `max_nesting`.
    pub(super) fn past_bound(&self) -> bool {
        self.profile_row()
            .and_then(|r| r.max_nesting)
            .is_some_and(|m| self.profile_depth > m)
    }

    pub(super) fn exceeds_bound(&self, n: &Node) -> bool {
        self.profile_row()
            .and_then(|r| r.max_nesting)
            .is_some_and(|m| self.profile_depth + usize::from(profile_container(n)) > m)
    }

    /// Whether a captioned block here degrades instead of rendering its `<figure>`.
    pub(super) fn figure_outside(&self) -> bool {
        !self.profile_allows_type("figure", true) || self.past_bound()
    }

    pub(super) fn profile_allows_type(&self, name: &str, block: bool) -> bool {
        self.profile_row()
            .is_none_or(|row| allows(row, name, block))
    }

    /// C2-H-165: a block outside the profile becomes paragraphs of its plain
    /// text behind the mark of its kind.
    pub(super) fn degrade_block(&mut self, n: &'r Node<'a>, depth: usize) {
        self.profile_loss(n, true);
        for p in self.degraded_written(n).unwrap_or_default() {
            self.line(depth, &format!("<p>{p}</p>"));
        }
    }

    pub(super) fn degrade_captioned(&mut self, n: &'r Node<'a>, depth: usize) {
        self.profile_loss(n, true);
        let mut paras = Vec::new();
        degraded_html(n, &mut paras, 0, self.written_cx());
        self.report_derived();
        for p in paras.into_iter().filter(|p| !p.is_empty()) {
            self.line(depth, &format!("<p>{p}</p>"));
        }
    }

    /// C2-N-074: a caption written as the paragraphs of a degraded block (C2-H-165).
    pub(super) fn degraded_caption(&mut self, caption: &Node<'_>, depth: usize) {
        let mut paras = Vec::new();
        for block in caption.children().into_iter().flatten() {
            degraded_html(block, &mut paras, 1, self.written_cx());
        }
        self.report_derived();
        for p in paras.into_iter().filter(|p| !p.is_empty()) {
            self.line(depth, &format!("<p>{p}</p>"));
        }
    }

    /// The context that measures degraded text: it draws nothing on the budget.
    fn degrade_cx(&self) -> Degrade<'_> {
        Degrade {
            smart: self.opts.smart_typography,
            xrefs: self.xref_labels(),
        }
    }

    /// The context of degraded text that is written: its cross-reference labels draw on the budget (C2-H-201).
    fn written_cx(&self) -> Degrade<'_> {
        Degrade {
            smart: self.opts.smart_typography,
            xrefs: self.charged_xref_labels(),
        }
    }

    /// The children that render: visible, and not degraded to nothing.
    pub(super) fn shown(&self, children: &'r [Node<'a>]) -> Vec<&'r Node<'a>> {
        let mut out = Vec::new();
        self.shown_into(children, &mut out);
        out
    }

    /// `shown`, appended to `out`.
    pub(super) fn shown_into(&self, children: &'r [Node<'a>], out: &mut Vec<&'r Node<'a>>) {
        // Without a profile row `visible` decides alone.
        if self.profile.is_none() {
            out.extend(children.iter().filter(|c| visible(c)));
            return;
        }
        out.extend(children.iter().filter(|c| self.paragraphs(c) != Some(0)));
    }

    /// The paragraphs a block leaves under the profile: 0 when it writes
    /// nothing, `None` when it is written as itself (C2-H-165).
    pub(super) fn paragraphs(&self, n: &Node) -> Option<usize> {
        if !visible(n)
            || matches!(n, Node::Paragraph(p) if self.only_comments(p.children))
            || self.emptied(n)
        {
            return Some(0);
        }
        self.degraded(n).map(|paras| paras.len())
    }

    /// The escaped paragraphs a block outside the profile leaves, none when
    /// it leaves no text (C2-H-165); `None` when the block is inside.
    pub(super) fn degraded(&self, n: &Node) -> Option<Vec<String>> {
        self.degraded_with(n, self.degrade_cx())
    }

    /// [`Self::degraded`] for paragraphs that are written: their cross-reference labels draw on the budget.
    pub(super) fn degraded_written(&mut self, n: &Node) -> Option<Vec<String>> {
        let paras = self.degraded_with(n, self.written_cx());
        self.report_derived();
        paras
    }

    /// Whether [`Self::degraded`] has a degraded form for `n`.
    pub(super) fn degrades(&self, n: &Node) -> bool {
        if captioned(n) {
            self.figure_outside()
        } else {
            !matches!(n, Node::Paragraph(_)) && !self.profile_allows(n, true)
        }
    }

    fn degraded_with(&self, n: &Node, cx: Degrade<'_>) -> Option<Vec<String>> {
        if !self.degrades(n) {
            return None;
        }
        let mut paras = Vec::new();
        degraded_html(n, &mut paras, 0, cx);
        paras.retain(|p| !p.is_empty());
        Some(paras)
    }

    /// C2-H-165: an inline node outside the profile becomes its plain text.
    pub(super) fn degrade_inline(&mut self, n: &Node, out: &mut String) {
        self.profile_loss(n, false);
        if let Node::Xref(x) = n {
            let target = x.href.and_then(|href| href.strip_prefix('#'));
            if let Some(text) = target.and_then(|id| self.xref_label_text(id, x.display)) {
                // C2-H-201: past the budget the degraded text is the key.
                if self.derived.charge(text.len(), n, |pos| self.file_of(pos)) {
                    out.push_str(text);
                } else {
                    esc::text(x.key, out);
                }
                self.report_derived();
                return;
            }
        }
        let mut s = String::new();
        self.written_cx().inline_plain(n, &mut s);
        self.report_derived();
        esc::text(&s, out);
    }
}

/// The row whose nodes a render degrades, and whether it degrades headings. The tree of a diff fragment is in the form
/// of its profile already.
pub(super) fn active(opts: &crate::options::RenderOptions) -> (Option<&'static ProfileRow>, bool) {
    if crate::resolve::fragment::profiled().is_some() {
        return (None, false);
    }
    let row = crate::tables::PROFILES
        .iter()
        .find(|p| p.name == opts.profile.as_str());
    let hides_headings = row.is_some_and(|row| !allows(row, "heading", true));
    // A row that restricts nothing answers every check as no row does.
    let row = row.filter(|row| {
        !row.denied_block.is_empty()
            || !row.denied_inline.is_empty()
            || row.allowed_block.is_some()
            || row.allowed_inline.is_some()
            || row.max_nesting.is_some()
    });
    (row, hides_headings)
}

pub(super) fn profile_container(n: &Node) -> bool {
    matches!(
        n,
        Node::List(_) | Node::BlockQuote(_) | Node::Div(_) | Node::Admonition(_)
    )
}

/// Whether `profile` admits the node type `ty` on its axis (C2-H-163).
pub(crate) fn admits(profile: crate::options::Profile, ty: &str, block: bool) -> bool {
    crate::tables::PROFILES
        .iter()
        .find(|row| row.name == profile.as_str())
        .is_none_or(|row| allows(row, ty, block))
}

fn allows(row: &ProfileRow, ty: &str, block: bool) -> bool {
    let (deny, allow) = if block {
        (row.denied_block, row.allowed_block)
    } else {
        (row.denied_inline, row.allowed_inline)
    };
    if deny.contains(&ty) {
        return false;
    }
    allow.is_none_or(|a| a.contains(&ty))
}

fn inline_plain_leaf(n: &Node, out: &mut String, smart: bool) -> bool {
    match n {
        Node::Text(t) => out.push_str(t.value),
        Node::Image(i) => {
            out.push_str("[img: ");
            out.push_str(i.alt.unwrap_or(""));
            out.push(']');
        }
        Node::NonBreakingSpace(_) => out.push('\u{a0}'),
        Node::HardBreak(_) | Node::SoftBreak(_) => out.push(' '),
        Node::SmartPunctuation(s) => out.push_str(if smart { s.glyph } else { s.source }),
        Node::FootnoteRef(r) => {
            out.push_str("[^");
            out.push_str(r.key);
            out.push(']');
        }
        Node::Comment(_) => {}
        Node::Code(c) => out.push_str(c.value),
        Node::Math(m) => out.push_str(m.value),
        Node::LiteralInline(l) => out.push_str(l.value),
        Node::RawInline(r) => out.push_str(r.value),
        Node::Autolink(a) => out.push_str(a.text.unwrap_or(a.href)),
        _ => return false,
    }
    true
}

#[cfg(test)]
fn code_spelling(value: &str, out: &mut String) {
    let runs: std::collections::HashSet<usize> = value
        .split(|c| c != '`')
        .map(str::len)
        .filter(|len| *len > 0)
        .collect();
    let mut tick_count = 1;
    while runs.contains(&tick_count) {
        tick_count += 1;
    }
    let ticks = "`".repeat(tick_count);
    out.push_str(&ticks);
    if value.starts_with('`') {
        out.push(' ');
    }
    out.push_str(value);
    if value.ends_with('`') {
        out.push(' ');
    }
    out.push_str(&ticks);
}

/// What a degraded block's text reads besides the nodes: the typography and the
/// cross-reference labels of the render (C2-H-096, C2-H-165).
#[derive(Clone, Copy)]
pub(super) struct Degrade<'x> {
    smart: bool,
    xrefs: super::XrefLabels<'x>,
}

impl Degrade<'_> {
    /// C2-H-165: inside a degraded block, childless code and math give their values.
    fn inlines(self, nodes: &[Node]) -> String {
        crate::resolve::plain::text_of_degraded_block(nodes, self.smart, &self.xrefs)
    }

    /// The degraded text of an inline node (C2-H-165), unescaped. Smart punctuation is its source with smart
    /// typography off (C2-H-078, C2-H-143).
    fn inline_plain(self, node: &Node, out: &mut String) {
        let mut pending = vec![node];
        while let Some(n) = pending.pop() {
            if inline_plain_leaf(n, out, self.smart) {
                continue;
            }
            match n {
                Node::Xref(x) => crate::resolve::plain::xref_text(n, x, &self.xrefs, out),
                Node::Symbol(s) => {
                    out.push(':');
                    out.push_str(s.name);
                    out.push(':');
                }
                Node::Mention(m) => {
                    out.push('@');
                    out.push_str(m.target);
                }
                Node::Tag(t) => {
                    out.push('#');
                    out.push_str(t.name);
                }
                Node::Abbreviation(a) => out.push_str(a.key),
                Node::CriticComment(_) => {}
                // These write the text that they write in a refused link.
                Node::Ruby(_) | Node::CitationGroup(_) | Node::CaptionNumber(_) => {
                    out.push_str(&crate::resolve::plain::text_of_degraded_link(
                        std::slice::from_ref(n),
                        self.smart,
                        &self.xrefs,
                    ));
                }
                other => {
                    let shown = crate::resolve::plain::shown_children(other);
                    pending.extend(shown.unwrap_or_default().iter().rev());
                }
            }
        }
    }
}

/// A block that renders as a `<figure>` for its caption (C2-H-165).
pub(super) fn captioned(n: &Node) -> bool {
    matches!(
        n,
        Node::Paragraph(_) | Node::CodeBlock(_) | Node::BlockQuote(_) | Node::BlockExtension(_)
    ) && crate::resolve::order::caption_of(n).is_some()
}

/// A paragraph of a degraded block: its lines of plain text, a hard break
/// between them (C2-H-165).
type Para = Vec<String>;

/// The escaped paragraphs a degraded block gives.
fn degraded_html(n: &Node, out: &mut Vec<String>, depth: usize, cx: Degrade<'_>) {
    let mut paras = Vec::new();
    degraded_paragraphs(n, &mut paras, depth, cx);
    out.extend(paras.iter().map(|lines| {
        lines
            .iter()
            .map(|l| esc::text_str(l))
            .collect::<Vec<_>>()
            .join("<br>\n")
    }));
}

/// The plain-text paragraphs a degraded block gives.
fn degraded_paragraphs(n: &Node, out: &mut Vec<Para>, depth: usize, cx: Degrade<'_>) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    degraded_body(n, out, depth, cx);
    if let Some(caption) = crate::resolve::order::caption_of(n) {
        for block in caption.children().into_iter().flatten() {
            degraded_paragraphs(block, out, depth + 1, cx);
        }
    }
}

fn degraded_body(n: &Node, out: &mut Vec<Para>, depth: usize, cx: Degrade<'_>) {
    if let Some(text) = degraded_simple_text(n, cx) {
        out.push(vec![text]);
        return;
    }
    let text = match n {
        Node::BlockQuote(q) => {
            let inner = block_text(&*q.children, cx);
            if inner.is_empty() {
                return;
            }
            format!("> {inner}")
        }
        Node::FigureGroup(_) => {
            degraded_figure(n, out, depth, cx);
            return;
        }
        Node::Table(t) => {
            out.push(table_text(t, cx));
            return;
        }
        Node::DefinitionList(d) => {
            degraded_definitions(d, out, depth, cx);
            return;
        }
        Node::BlockExtension(_) => {
            degraded_extension(n, out, depth, cx);
            return;
        }
        Node::LeafExtension(x) => cx.inlines(x.children),
        Node::Comment(_)
        | Node::Frontmatter(_)
        | Node::LinkReferenceDefinition(_)
        | Node::AbbreviationDef(_)
        | Node::SnippetDefinition(_)
        | Node::CitationDefinition(_)
        | Node::Footnote(_) => return,
        other => match other.children() {
            Some(c) if c.iter().any(is_block) => {
                for b in c {
                    degraded_paragraphs(b, out, depth + 1, cx);
                }
                return;
            }
            Some(c) => cx.inlines(c),
            None => String::new(),
        },
    };
    out.push(vec![text]);
}

fn degraded_extension(n: &Node, out: &mut Vec<Para>, depth: usize, cx: Degrade<'_>) {
    let Node::BlockExtension(ext) = n else { return };
    let caption = crate::resolve::view::list_table_caption(ext);
    if !caption.is_empty() {
        out.push(vec![titled_text(caption, &*ext.fallback, cx)]);
        return;
    }
    // C2-H-165: the fallback owns the visible blocks. The outer extension
    // emits a claimed fence's caption once, after its body.
    if crate::resolve::order::captioned_fence(n).is_some() {
        if let Some(core) = ext.fallback.first() {
            degraded_body(core, out, depth + 1, cx);
        }
    } else {
        for block in ext.fallback.iter() {
            degraded_paragraphs(block, out, depth + 1, cx);
        }
    }
}

fn degraded_figure(n: &Node, out: &mut Vec<Para>, depth: usize, cx: Degrade<'_>) {
    n.children()
        .into_iter()
        .flatten()
        .for_each(|b| degraded_paragraphs(b, out, depth + 1, cx));
}

fn degraded_definitions(
    d: &crate::ast::DefinitionList,
    out: &mut Vec<Para>,
    depth: usize,
    cx: Degrade<'_>,
) {
    for c in d.children.iter() {
        match c {
            Node::DefinitionTerm(t) => {
                out.push(vec![cx.inlines(&*t.children)]);
            }
            Node::DefinitionDescription(x) => x
                .children
                .iter()
                .for_each(|b| degraded_paragraphs(b, out, depth + 1, cx)),
            _ => {}
        }
    }
}

fn degraded_simple_text(n: &Node, cx: Degrade<'_>) -> Option<String> {
    Some(match n {
        Node::Heading(h) => format!(
            "{} {}",
            "#".repeat(usize::try_from(h.level).unwrap_or(1)),
            cx.inlines(&*h.children)
        ),
        Node::List(l) => {
            let items: Vec<String> = l
                .children
                .iter()
                .filter_map(|i| {
                    let text = block_text(i.children().unwrap_or_default(), cx);
                    (!text.is_empty()).then(|| format!("- {text}"))
                })
                .collect();
            items.join(" ")
        }
        Node::ThematicBreak(_) => "---".to_string(),
        // Gap HTML-016: the final line break of the value is not written.
        Node::CodeBlock(c) => c.value.strip_suffix('\n').unwrap_or(c.value).to_string(),
        Node::RawBlock(r) => r.value.strip_suffix('\n').unwrap_or(r.value).to_string(),
        Node::Div(_) | Node::Admonition(_) | Node::Directive(_) => {
            let (_, _, children, title, _) = super::block::div_parts(n);
            titled_text(title.unwrap_or_default(), children, cx)
        }
        Node::Include(i) => super::block::include_text(i),
        Node::Paragraph(p) => cx.inlines(&*p.children),
        // A line block is one leaf block in a degraded profile. Empty lines
        // contribute nothing; each remaining line keeps its leading spaces.
        Node::LineBlock(lb) => block_text(lb.children, cx),
        // Leaves of inline content: an inline node with children is no block here.
        Node::CellParagraph(p) => cx.inlines(&*p.children),
        Node::Line(l) => cx.inlines(&*l.children),
        _ => return None,
    })
}

/// The text of a title and of the blocks below it, a space between them.
fn titled_text(title: &[Node], blocks: &[Node], cx: Degrade<'_>) -> String {
    let mut parts = vec![cx.inlines(title), block_text(blocks, cx)];
    parts.retain(|part| !part.is_empty());
    parts.join(" ")
}

fn is_block(n: &Node) -> bool {
    !matches!(n.type_name(), "text" | "soft_break" | "hard_break")
        && n.children().is_some()
        && !n.type_name().ends_with("_inline")
}

/// The blocks of a container joined by single spaces, each hard break of
/// theirs one space too (C2-H-165).
fn block_text(children: &[Node], cx: Degrade<'_>) -> String {
    let mut paras = Vec::new();
    for c in children {
        degraded_paragraphs(c, &mut paras, 1, cx);
    }
    let lines: Vec<String> = paras
        .into_iter()
        .flatten()
        .filter(|l| !l.is_empty())
        .collect();
    lines.join(" ")
}

/// One line per row, cells joined by ` | `.
fn table_text(t: &crate::ast::Table, cx: Degrade<'_>) -> Para {
    crate::resolve::table::rows(t)
        .into_iter()
        .map(|(r, _)| {
            let cells: Vec<String> = r
                .children()
                .into_iter()
                .flatten()
                .filter(|c| !matches!(c, Node::TableCell(cell) if cell.span.is_some()))
                .map(|c| block_text(c.children().unwrap_or_default(), cx))
                .collect();
            cells.join(" | ")
        })
        .collect()
}

#[cfg(test)]
mod code_spelling_tests {
    use super::code_spelling;

    #[test]
    fn c2_w_077_one_sided_space_needs_no_padding() {
        let mut out = String::new();
        code_spelling(" a", &mut out);
        assert_eq!(out, "` a`");
    }

    #[test]
    fn c2_w_077_uses_shortest_absent_backtick_run() {
        let mut out = String::new();
        code_spelling("a`b```c", &mut out);
        assert_eq!(out, "``a`b```c``");
    }
}
