//! Resolution order, generated ids and cross-reference labels for one render.
use super::{Document, Node, Order, RenderOptions, Renderer, authored_name, esc, heading_id};
use crate::resolve::order::{addr, caption_of, is_panel, mark_of};
use crate::resolve::{label_key, nodes_where, plain, slug};
use std::collections::{HashMap, HashSet, hash_map::Entry};

impl Renderer<'_, '_> {
    pub(super) fn index(&mut self) {
        let doc = self.doc;
        for c in doc.children.iter() {
            if let Node::LinkReferenceDefinition(d) = c {
                self.links.entry(d.key).or_insert(d);
            }
        }
        // Gap HTML-015: a note whose marks the profile degrades is not written.
        self.shown = self
            .order
            .notes
            .iter()
            .map(|n| {
                self.profile_allows_type(
                    if matches!(n.node, Node::Footnote(_)) {
                        "footnote_ref"
                    } else {
                        "inline_footnote"
                    },
                    false,
                )
            })
            .collect();
        self.placing = if self.shown.contains(&true) {
            doc.children.iter().find(|c| matches!(c, Node::Directive(d) if d.kind == crate::ast::DirectiveKind::Footnotes)).map(addr)
        } else {
            None
        };
        self.targets();
        self.generated_ids();
    }

    /// The text of each cross-reference target (C2-H-096).
    pub(super) fn targets(&mut self) {
        if !self
            .order
            .visits
            .iter()
            .any(|v| matches!(v.node, Node::Xref(_)))
        {
            return;
        }
        let quotes = self
            .opts
            .smart_typography
            .then(|| self.hook.and_then(|h| h.quotes()))
            .flatten();
        for (id, text, title) in
            target_texts(self.doc, &self.order, self.opts, quotes, self.opts.smart_typography)
        {
            self.add_target(id, &text, title);
        }
        // A diff fragment's own targets come first, as a transform may have changed them.
        if let Some(facts) = crate::resolve::fragment::current() {
            self.fragment_targets(&facts);
        }
    }

    /// C2-H-219: a diff fragment reads the targets its cross-references name from its whole tree.
    fn fragment_targets(&mut self, facts: &crate::resolve::fragment::Facts) {
        let ids: Vec<String> = self
            .order
            .visits
            .iter()
            .filter_map(|v| match v.node {
                Node::Xref(x) => x
                    .href
                    .map(|href| href.strip_prefix('#').unwrap_or(href).to_string()),
                _ => None,
            })
            .collect();
        for id in ids {
            if let Some((text, title)) = facts.target_text(&id) {
                self.add_target(id, text, title.clone());
            }
        }
    }

    fn add_target(&mut self, id: String, text: &str, title: Option<String>) {
        if self.opts.xref_display {
            if let Entry::Vacant(slot) = self.xref_text.entry(id.clone()) {
                if let Some(title) = title {
                    let full = if title.is_empty() {
                        text.to_string()
                    } else {
                        format!("{text}: {title}")
                    };
                    self.xref_forms
                        .insert(id, (esc::text_str(&title), esc::text_str(&full)));
                }
                slot.insert(esc::text_str(text));
            }
        } else {
            self.xref_text
                .entry(id)
                .or_insert_with(|| esc::text_str(text));
        }
    }

    /// C2-H-156: `adm-N` for titled admonitions and the titled placing
    /// directive, after every authored id and generated heading id.
    fn generated_ids(&mut self) {
        if self.order.notes.is_empty()
            && !self.order.visits.iter().any(|visit| {
                matches!(visit.node, Node::Admonition(a) if a.title.is_some())
                    || matches!(visit.node, Node::Directive(d) if d.title.is_some())
            })
        {
            return;
        }
        let mut ids = Allocator::new(self.doc.children);
        self.admonition_ids(&mut ids);
        self.note_ids(&mut ids);
        self.displaced_ids = ids.displaced;
    }

    fn admonition_ids(&mut self, ids: &mut Allocator) {
        let placing = self.placing;
        let titled = |v: &crate::resolve::order::Visit<'_, '_>| match v.node {
            Node::Admonition(a) => a.title.is_some() && !authored_name(a.attrs),
            Node::Directive(d) => d.title.is_some() && placing == Some(addr(v.node)),
            _ => false,
        };
        if !self.order.visits.iter().any(titled) {
            return;
        }
        let mut n = 0usize;
        for v in &self.order.visits {
            if titled(v) {
                n += 1;
                let id = ids.allocate(format!("adm-{n}"));
                self.adm_ids.insert(addr(v.node), id);
            }
        }
    }

    fn note_ids(&mut self, ids: &mut Allocator) {
        self.note_ids = vec![String::new(); self.order.notes.len()];
        let mut counts = vec![0usize; self.order.notes.len()];
        for visit in &self.order.visits {
            let Some(num) = self.order.number.get(&addr(visit.node)).copied() else {
                continue;
            };
            let Some(count) = counts.get_mut(num.saturating_sub(1)) else {
                continue;
            };
            if *count == 0
                && let Some(slot) = self.note_ids.get_mut(num - 1)
            {
                *slot = ids.allocate(format!("fn{num}"));
            }
            *count += 1;
            let base = if *count == 1 {
                format!("fnref{num}")
            } else {
                format!("fnref{num}-{count}")
            };
            let id = visit
                .node
                .attrs()
                .and_then(|a| a.id)
                .map_or_else(|| ids.allocate(base), str::to_string);
            self.mark_ids.insert(addr(visit.node), id);
        }
    }
}

/// The ids that a render gives notes, their marks and titled blocks (C2-H-156, C2-H-202), without authored ones.
pub(crate) struct Allocated {
    pub ids: Vec<String>,
    /// The ids that some of them would have, had nothing else taken them.
    pub displaced: Vec<String>,
}

/// The ids that a render of the resolved `doc` allocates.
pub(crate) fn allocated_ids(doc: &Document<'_>, opts: &RenderOptions) -> Allocated {
    let mut renderer = Renderer::new(doc, opts, &crate::STANDARD_SPELLER);
    for visit in &renderer.order.visits {
        if visit.node.attrs().is_some_and(|a| a.id.is_some()) {
            renderer.mark_ids.remove(&addr(visit.node));
        }
    }
    let marks = renderer.mark_ids.into_values();
    Allocated {
        ids: marks
            .chain(renderer.adm_ids.into_values())
            .chain(renderer.note_ids)
            .collect(),
        displaced: renderer.displaced_ids,
    }
}

/// The text of each cross-reference target of a resolved document, by id,
/// unescaped (C2-H-095, C2-H-096); the first of an id wins.
pub(crate) fn xref_targets_with_quotes(
    doc: &Document<'_>,
    opts: &RenderOptions,
    quotes: Option<&crate::resolve::plain::QuoteGlyphs>,
    smart: bool,
) -> HashMap<String, String> {
    let order = Order::build(doc);
    let mut texts = HashMap::new();
    for (id, text, _) in target_texts(doc, &order, opts, quotes, smart) {
        texts.entry(id).or_insert(text);
    }
    texts
}

/// The targets of a resolved document in order, before the first-wins rule.
pub(crate) fn document_target_texts(
    doc: &Document<'_>,
    opts: &RenderOptions,
    quotes: Option<&crate::resolve::plain::QuoteGlyphs>,
) -> Vec<(String, String, Option<String>)> {
    let order = Order::build(doc);
    target_texts(doc, &order, opts, quotes, opts.smart_typography)
}

/// The id of a target, its text and its title.
type TargetText = (String, String, Option<String>);

/// The targets before the first-wins rule, those that share an authored id in document order.
fn target_texts(
    doc: &Document<'_>,
    order: &Order<'_, '_>,
    opts: &RenderOptions,
    quotes: Option<&crate::resolve::plain::QuoteGlyphs>,
    smart: bool,
) -> Vec<TargetText> {
    let mut out = visited_targets(order, opts, quotes, smart);
    // C2-H-024, C2-A-039: resolution visits a note behind the document body and a panel before its group.
    let mut ids = HashSet::new();
    if out.iter().any(|(_, target)| !ids.insert(target.0.as_str())) {
        let _view = crate::resolve::view::scope();
        let nodes = nodes_where(doc.children, |n| {
            matches!(n, Node::Heading(_)) || n.attrs().is_some()
        });
        let place: HashMap<_, _> = nodes.iter().map(|n| addr(n)).zip(0..).collect();
        out.sort_by_key(|(node, _)| place.get(node).copied().unwrap_or(usize::MAX));
    }
    out.into_iter().map(|(_, target)| target).collect()
}

/// The targets in resolution order, each with the address of its node.
fn visited_targets(
    order: &Order<'_, '_>,
    opts: &RenderOptions,
    quotes: Option<&crate::resolve::plain::QuoteGlyphs>,
    smart: bool,
) -> Vec<(usize, TargetText)> {
    let mut out = Vec::new();
    for v in &order.visits {
        if let Node::FigureGroup(group) = v.node {
            out.extend(panel_targets(group, opts, quotes, smart));
        }
        let (id, text, title) = match v.node {
            Node::Heading(h) => match heading_id(v.node) {
                Some(id) => (
                    id.to_string(),
                    plain::text_of_with_style(h.children, quotes, smart),
                    None,
                ),
                None => continue,
            },
            n => {
                let Some((Node::CaptionNumber(c), before)) = caption_of(n).and_then(mark_of) else {
                    continue;
                };
                let (Some(num), Some(id)) = (c.n, n.attrs().and_then(|a| a.id)) else {
                    continue;
                };
                let label = label_key(before, Some(&opts.symbols));
                let text = if label.is_empty() {
                    num.to_string()
                } else {
                    format!("{label} {num}")
                };
                let title = opts
                    .xref_display
                    .then(|| caption_of(n).map(|caption| caption_title(caption, quotes, smart)))
                    .flatten();
                (id.to_string(), text, title)
            }
        };
        out.push((addr(v.node), (id, text, title)));
    }
    out
}

fn panel_targets(
    group: &crate::ast::FigureGroup<'_>,
    opts: &RenderOptions,
    quotes: Option<&plain::QuoteGlyphs>,
    smart: bool,
) -> Vec<(usize, TargetText)> {
    let Some((Node::CaptionNumber(number), before)) = group.caption.as_deref().and_then(mark_of)
    else {
        return Vec::new();
    };
    let Some(number) = number.n else {
        return Vec::new();
    };
    let label = label_key(before, Some(&opts.symbols));
    group
        .children
        .iter()
        .filter(|node| is_panel(node))
        .enumerate()
        .filter_map(|(index, panel)| {
            let id = panel.attrs().and_then(|attrs| attrs.id)?;
            let letter = panel_letter(index);
            let text = if label.is_empty() {
                format!("{number}{letter}")
            } else {
                format!("{label} {number}{letter}")
            };
            let title = opts.xref_display.then(|| {
                caption_of(panel)
                    .map_or_else(String::new, |caption| caption_title(caption, quotes, smart))
            });
            Some((addr(panel), (id.to_string(), text, title)))
        })
        .collect()
}

/// C2-H-096: remove the marked number and punctuation behind it, then read all caption blocks.
fn caption_title(caption: &Node<'_>, quotes: Option<&plain::QuoteGlyphs>, smart: bool) -> String {
    let Node::Caption(c) = caption else {
        return String::new();
    };
    let mut parts = Vec::new();
    let mut found_mark = false;
    for block in c.children.iter() {
        let children = match block {
            Node::Paragraph(p) => Some(&*p.children),
            Node::Heading(h) => Some(&*h.children),
            _ => None,
        };
        if !found_mark
            && let Some(children) = children
            && let Some(at) = children
                .iter()
                .position(|n| matches!(n, Node::CaptionNumber(_)))
        {
            found_mark = true;
            let tail = plain::text_of_with_style(
                children.get(at + 1..).unwrap_or_default(),
                quotes,
                smart,
            );
            let trimmed =
                tail.trim_start_matches(|c: char| c.is_whitespace() || ":;,.!?–—-".contains(c));
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        } else {
            let block = std::slice::from_ref(block);
            parts.extend(caption_block_text(block, quotes, smart));
        }
    }
    parts.join(" ")
}

fn caption_block_text(
    nodes: &[Node<'_>],
    quotes: Option<&plain::QuoteGlyphs>,
    smart: bool,
) -> Vec<String> {
    let mut parts = Vec::new();
    let mut walk = crate::ast::preorder::Walk::new(nodes, ());
    while let Some((node, ())) = walk.next() {
        match node {
            Node::Paragraph(p) => parts.push(plain::text_of_with_style(p.children, quotes, smart)),
            Node::Heading(h) => parts.push(plain::text_of_with_style(h.children, quotes, smart)),
            _ => walk.list(node.children().unwrap_or_default(), ()),
        }
    }
    parts
}

fn panel_letter(mut index: usize) -> String {
    let mut letters = Vec::new();
    loop {
        let letter = u8::try_from(index % 26).unwrap_or(0);
        letters.push(char::from(b'a' + letter));
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    letters.into_iter().rev().collect()
}

fn reserve_ids(nodes: &[Node], taken: &mut slug::Taken) {
    let mut walk = crate::resolve::walk::Slots::new(nodes, ());
    while let Some((n, ())) = walk.next() {
        // An include writes no element of its own, so its id takes no name.
        if let Some(id) = n.attrs().and_then(|a| a.id)
            && !matches!(n, Node::Include(_))
            && (id.starts_with("fn") || id.starts_with("adm-"))
        {
            taken.reserve(id);
        }
        if let Node::Heading(h) = n
            && let Some(id) = &h.generated_id
            && (id.starts_with("fn") || id.starts_with("adm-"))
        {
            taken.reserve(id);
        }
        // C2-H-024: no element carries an id in the value of a snippet definition.
        if !matches!(n, Node::SnippetDefinition(_)) {
            walk.descend(n, ());
        }
    }
}

/// Gives the ids of C2-H-156 and C2-H-202 behind those that the document holds.
struct Allocator {
    taken: slug::Taken,
    /// Nothing can collide where the document holds no id of this kind.
    collisions: bool,
    displaced: Vec<String>,
}

impl Allocator {
    fn new(nodes: &[Node]) -> Self {
        let mut taken = slug::Taken::default();
        reserve_ids(nodes, &mut taken);
        Self {
            collisions: !taken.is_empty(),
            taken,
            displaced: Vec::new(),
        }
    }

    fn allocate(&mut self, base: String) -> String {
        if !self.collisions {
            return base;
        }
        let id = self.taken.unique(&base);
        if id != base {
            self.displaced.push(base);
        }
        id
    }
}
