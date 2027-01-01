//! An include failure has the same source ancestry before and after a claim.
//! A named slot takes precedence over its copy in a fallback.

use crate::ast::{ExtensionForm, Node, owned};
use crate::diagnostic::Diagnostic;
use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

type Chain = Vec<Range<usize>>;

#[derive(Default)]
pub(crate) struct IncludePaths {
    paths: HashMap<Chain, (usize, String)>,
    chain: Chain,
    path: String,
}

impl IncludePaths {
    pub(crate) fn for_owned(nodes: &[owned::Node]) -> Self {
        let mut paths = Self::default();
        paths.list(nodes);
        paths
    }

    pub(crate) fn remap(nodes: &[Node<'_>], diagnostics: &mut [Diagnostic]) {
        let paths = std::cell::OnceCell::new();
        for entry in diagnostics {
            // `Duplicates` places these.
            if entry.code == super::duplicates::CODE {
                continue;
            }
            let Some(pos) = entry.pos else { continue };
            let Some(path) = entry.path.as_mut() else {
                continue;
            };
            if !Self::is_failure(entry.code) {
                remap_owner(nodes, path);
                continue;
            }
            let index = paths.get_or_init(|| {
                let mut index = Self::default();
                index.list(nodes);
                index
            });
            let sites = entry
                .included_by
                .iter()
                .map(|s| s.start_offset..s.end_offset);
            entry.path = index.lookup(sites, pos.start()..pos.end());
        }
    }

    pub(crate) fn owned_owner(nodes: &[owned::Node], path: &mut String) {
        remap_owner(nodes, path);
    }

    pub(crate) fn is_failure(code: &str) -> bool {
        crate::tables::INCLUDE_CAUSES
            .iter()
            .any(|(_, cause)| code == *cause)
    }

    pub(crate) fn lookup(
        &self,
        sites: impl Iterator<Item = Range<usize>>,
        own: Range<usize>,
    ) -> Option<String> {
        let chain: Chain = sites.chain(std::iter::once(own)).collect();
        self.paths.get(&chain).map(|(_, path)| path.clone())
    }

    /// Reads the sites in `nodes` and below. The open lists wait in a `Vec`, as a chain of includes nests past the
    /// depth of one file.
    fn list<N: Branch>(&mut self, nodes: &[N]) {
        use std::fmt::Write as _;
        let mut open = vec![Level {
            nodes: nodes.iter().enumerate(),
            field: Cow::Borrowed("children"),
            depth: 0,
            path: 0,
            chain: 0,
        }];
        while let Some(level) = open.last_mut() {
            self.path.truncate(level.path);
            self.chain.truncate(level.chain);
            let depth = level.depth;
            let Some((i, node)) = level.nodes.next() else {
                open.pop();
                continue;
            };
            let _ = write!(self.path, "/{}/{i}", level.field);
            if let Some(range) = node.site() {
                self.chain.push(range);
                self.site(depth);
            }
            let first = open.len();
            node.lists(&mut |field, nodes, deeper| {
                open.push(Level {
                    nodes: nodes.iter().enumerate(),
                    field,
                    depth: depth + deeper,
                    path: self.path.len(),
                    chain: self.chain.len(),
                });
            });
            crate::ast::preorder::reverse_from(&mut open, first);
        }
    }

    /// Keeps the path of the include at the end of the chain, unless one outside a fallback is known.
    fn site(&mut self, depth: usize) {
        let known = self.paths.get(&self.chain);
        if known.is_none_or(|(best, _)| depth < *best) {
            self.paths
                .insert(self.chain.clone(), (depth, self.path.clone()));
        }
    }
}

/// A list that is being read: its field, how many fallbacks it stands in, and the lengths of the path and the chain
/// of the node that holds it.
struct Level<'r, N> {
    nodes: std::iter::Enumerate<std::slice::Iter<'r, N>>,
    field: Cow<'r, str>,
    depth: usize,
    path: usize,
    chain: usize,
}

fn slot_field(name: &str) -> Cow<'_, str> {
    let escaped = name.replace('~', "~0").replace('/', "~1");
    Cow::Owned(format!("slots/{escaped}"))
}

/// The named lists that preserve a core node's children in order. Code
/// panels need separate handling because their slot filters out comments.
#[derive(Clone, Copy)]
pub(crate) enum Slot {
    Body,
    Tabs,
    Rows,
    Panels,
    Value,
    Text,
    Term,
    Title,
    Caption,
}

impl Slot {
    pub(crate) const BLOCK: [Self; 3] = [Self::Body, Self::Tabs, Self::Rows];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::Tabs => "tabs",
            Self::Rows => "rows",
            Self::Panels => "panels",
            Self::Value => "value",
            Self::Text => "text",
            Self::Term => "term",
            Self::Title => "title",
            Self::Caption => "caption",
        }
    }
}

enum Field {
    Children,
    Title,
    Fallback,
    Slot(Slot),
}

impl std::fmt::Display for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Children => f.write_str("children"),
            Self::Title => f.write_str("title"),
            Self::Fallback => f.write_str("fallback"),
            Self::Slot(slot) => write!(f, "slots/{}", slot.name()),
        }
    }
}

/// A claim can move a child or replace it with a scalar. In the latter
/// case prefer a retained core copy, then the claim that consumed it.
fn remap_owner<N: Branch>(nodes: &[N], path: &mut String) {
    use std::fmt::Write as _;
    let mut rest = path.as_str();
    let mut parent: Option<&N> = None;
    let mut mapped = String::new();
    let mut fallback = None;
    while let Some(tail) = rest.strip_prefix("/children/") {
        let key = tail.split('/').next().unwrap_or_default();
        let Ok(at) = key.parse::<usize>() else { break };
        let next = match parent {
            None => nodes.get(at).map(|node| (Field::Children, at, node)),
            Some(node) => node.child(at),
        };
        let Some((field, index, node)) = next else {
            if let Some((length, index, suffix)) = fallback {
                mapped.truncate(length);
                let _ = write!(mapped, "/fallback/{index}{suffix}");
                rest = "";
            } else if parent.is_some_and(|node| node.form().is_some()) {
                rest = "";
            }
            break;
        };
        if let Some(current) = parent
            && let Some(offset) = current.body_offset()
        {
            fallback = Some((mapped.len(), offset + at, &tail[key.len()..]));
        }
        let _ = write!(mapped, "/{field}/{index}");
        rest = &tail[key.len()..];
        parent = Some(node);
    }
    append_tail(parent, rest, &mut mapped);
    *path = mapped;
}

/// A title or caption can itself contain a claimed inline. Keep walking
/// its children after selecting the surviving field of the block.
fn append_tail<N: Branch>(parent: Option<&N>, rest: &str, mapped: &mut String) {
    use std::fmt::Write as _;
    let Some(node) = parent else {
        mapped.push_str(rest);
        return;
    };
    if node.form() == Some(ExtensionForm::Fence)
        && (rest.starts_with("/caption") || rest.starts_with("/title/"))
        && let Some(core) = node.fallback().and_then(|nodes| nodes.first())
    {
        mapped.push_str("/fallback/0");
        append_tail(Some(core), rest, mapped);
    } else if let Some(tail) = rest.strip_prefix("/title/") {
        if let Some((field, title)) = node.title() {
            let _ = write!(mapped, "/{field}");
            append_list(title, tail, mapped);
        }
        // A title retained only as source text has no subtree.
    } else if let Some(tail) = rest.strip_prefix("/caption/children/")
        && let Some(caption) = node.caption()
    {
        mapped.push_str("/caption/children");
        append_list(caption.children_list(), tail, mapped);
    } else {
        mapped.push_str(rest);
    }
}

fn append_list<N: Branch>(nodes: &[N], tail: &str, mapped: &mut String) {
    let mut path = format!("/children/{tail}");
    remap_owner(nodes, &mut path);
    if let Some(suffix) = path.strip_prefix("/children") {
        mapped.push_str(suffix);
    }
}

trait Branch: Sized {
    fn slot(&self, slot: Slot) -> Option<&[Self]>;
    fn form(&self) -> Option<ExtensionForm>;
    fn fallback(&self) -> Option<&[Self]>;
    fn children_list(&self) -> &[Self];
    fn start(&self) -> Option<usize>;
    fn comment(&self) -> bool;
    fn core_title(&self) -> Option<&[Self]>;
    fn caption(&self) -> Option<&Self>;
    fn site(&self) -> Option<Range<usize>>;
    /// Gives each list with its field and the number of fallbacks it adds.
    fn lists<'r>(&'r self, f: &mut dyn FnMut(Cow<'r, str>, &'r [Self], usize));

    fn title(&self) -> Option<(Field, &[Self])> {
        if self.form() == Some(ExtensionForm::Div) {
            return [Slot::Caption, Slot::Title]
                .into_iter()
                .find_map(|slot| self.slot(slot).map(|title| (Field::Slot(slot), title)));
        }
        Some((Field::Title, self.core_title()?))
    }

    fn body_offset(&self) -> Option<usize> {
        self.fallback()?
            .len()
            .checked_sub(self.slot(Slot::Body)?.len())
    }

    fn child(&self, at: usize) -> Option<(Field, usize, &Self)> {
        let slots: &[Slot] = match self.form() {
            Some(ExtensionForm::Inline) => &[Slot::Value, Slot::Text, Slot::Term],
            Some(ExtensionForm::Div) => &Slot::BLOCK,
            _ => &[],
        };
        for &slot in slots {
            if let Some(nodes) = self.slot(slot) {
                return Some((Field::Slot(slot), at, nodes.get(at)?));
            }
        }
        if let Some(panels) = self.slot(Slot::Panels) {
            let item = self.fallback()?.get(at)?;
            if item.comment() {
                return Some((Field::Fallback, at, item));
            }
            let index = panels
                .binary_search_by_key(&item.start(), Self::start)
                .ok()?;
            return Some((Field::Slot(Slot::Panels), index, panels.get(index)?));
        }
        Some((Field::Children, at, self.children_list().get(at)?))
    }
}

impl Branch for Node<'_> {
    fn slot(&self, slot: Slot) -> Option<&[Self]> {
        match self {
            Self::BlockExtension(ext) => {
                crate::ast::extension::slot(ext.slots.as_deref()?, slot.name())
            }
            Self::InlineExtension(ext) => {
                crate::ast::extension::slot(ext.slots.as_deref()?, slot.name())
            }
            _ => None,
        }
    }

    fn form(&self) -> Option<ExtensionForm> {
        match self {
            Self::BlockExtension(ext) => Some(ext.source.as_ref()?.form),
            Self::InlineExtension(ext) => Some(ext.source.as_ref()?.form),
            _ => None,
        }
    }

    fn fallback(&self) -> Option<&[Self]> {
        let Self::BlockExtension(ext) = self else {
            return None;
        };
        Some(ext.fallback)
    }

    fn children_list(&self) -> &[Self] {
        self.children().unwrap_or_default()
    }

    fn start(&self) -> Option<usize> {
        self.pos().map(crate::ast::Pos::start)
    }

    fn core_title(&self) -> Option<&[Self]> {
        match self {
            Self::Admonition(n) => n.title.as_deref(),
            Self::Directive(n) => n.title.as_deref(),
            Self::Div(n) => n.title.as_deref(),
            Self::CodeBlock(n) => n.title.as_deref(),
            _ => None,
        }
    }

    fn caption(&self) -> Option<&Self> {
        crate::resolve::order::caption_of(self)
    }

    fn comment(&self) -> bool {
        matches!(self, Self::Comment(_))
    }

    fn site(&self) -> Option<Range<usize>> {
        let Self::Include(include) = self else {
            return None;
        };
        let pos = include.pos?;
        Some(pos.start()..pos.end())
    }

    fn lists<'r>(&'r self, f: &mut dyn FnMut(Cow<'r, str>, &'r [Self], usize)) {
        if let Some(children) = self.children() {
            f("children".into(), children, 0);
        }
        if let Self::BlockExtension(ext) = self {
            f("fallback".into(), ext.fallback, 1);
            for slot in ext.slots.as_deref().into_iter().flatten() {
                f(slot_field(slot.name), slot.nodes, 0);
            }
        }
    }
}

impl Branch for owned::Node {
    fn slot(&self, slot: Slot) -> Option<&[Self]> {
        match self {
            Self::BlockExtension(ext) => ext.slot(slot.name()).map(owned::Children::as_slice),
            Self::InlineExtension(ext) => ext.slot(slot.name()).map(owned::Children::as_slice),
            _ => None,
        }
    }

    fn form(&self) -> Option<ExtensionForm> {
        match self {
            Self::BlockExtension(ext) => Some(ext.source.as_ref()?.form),
            Self::InlineExtension(ext) => Some(ext.source.as_ref()?.form),
            _ => None,
        }
    }

    fn fallback(&self) -> Option<&[Self]> {
        let Self::BlockExtension(ext) = self else {
            return None;
        };
        Some(ext.fallback.as_slice())
    }

    fn children_list(&self) -> &[Self] {
        self.children()
            .map(owned::Children::as_slice)
            .unwrap_or_default()
    }

    fn start(&self) -> Option<usize> {
        self.pos().map(crate::ast::owned::Pos::start)
    }

    fn core_title(&self) -> Option<&[Self]> {
        match self {
            Self::Admonition(n) => n.title.as_deref(),
            Self::Directive(n) => n.title.as_deref(),
            Self::Div(n) => n.title.as_deref(),
            Self::CodeBlock(n) => n.title.as_deref(),
            _ => None,
        }
    }

    fn caption(&self) -> Option<&Self> {
        match self {
            Self::Paragraph(n) => n.caption.as_deref(),
            Self::BlockQuote(n) => n.caption.as_deref(),
            Self::CodeBlock(n) => n.caption.as_deref(),
            Self::FigureGroup(n) => n.caption.as_deref(),
            Self::Table(n) => n.caption.as_deref(),
            Self::Include(n) => n.caption.as_deref(),
            _ => None,
        }
    }

    fn comment(&self) -> bool {
        matches!(self, Self::Comment(_))
    }

    fn site(&self) -> Option<Range<usize>> {
        let Self::Include(include) = self else {
            return None;
        };
        let pos = include.pos.as_ref()?;
        Some(pos.start()..pos.end())
    }

    fn lists<'r>(&'r self, f: &mut dyn FnMut(Cow<'r, str>, &'r [Self], usize)) {
        if let Some(children) = self.children() {
            f("children".into(), children.as_slice(), 0);
        }
        if let Self::BlockExtension(ext) = self {
            f("fallback".into(), ext.fallback.as_slice(), 1);
            for slot in ext.slots.iter().flatten() {
                f(slot_field(slot.name()), slot.nodes.as_slice(), 0);
            }
        }
    }
}
