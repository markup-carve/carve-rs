//! Include expansion (`includes.md`, C2-N): the `includes` option, the
//! resolver a host gives, and the expansion of the include nodes of a parsed
//! tree, which runs after the parse and before resolution (C2-N-006).

mod code;
mod expand;
#[cfg(feature = "fs")]
pub mod fs;
pub(crate) mod lines;
mod projection;
pub(crate) use projection::Projection;
mod section;
mod shift;

pub(crate) use expand::{expand, holds_blocks, no_resolver};
pub(crate) use lines::is_carve_region_marker;
pub(crate) use section::is_definition;

/// A region of an included file as `@region:name` selects it (C2-N-037 to
/// C2-N-043): its text and its one-based first and last line. An empty region
/// has an end one less than its start.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Region {
    /// The lines as they stand, or for a code include the payload: each line
    /// without its ending, followed by one line feed.
    pub text: String,
    /// The first selected line.
    pub start: usize,
    /// The last selected line.
    pub end: usize,
}

/// Why a region selects nothing (C2-N-041); `Display` gives the reason of
/// `region_invalid`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RegionError {
    /// A marker of the file is malformed or unmatched, or a name repeats.
    Malformed,
    /// No marker opens the region.
    Missing,
}

impl RegionError {
    /// The reason text, as carve-js `includeRegion` reports it.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Malformed => "has a malformed or unmatched marker in the file",
            Self::Missing => "is not opened in the file",
        }
    }
}

impl std::fmt::Display for RegionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.reason())
    }
}

impl std::error::Error for RegionError {}

/// How [`include_region`] reads the file text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RegionOptions {
    /// Read the markers as an `@code` include does: comment-only marker lines.
    pub code: bool,
}

/// C2-N-037 to C2-N-043: the region `name` of the file text `text` as an
/// include directive selects it; `options.code` as `@code` does.
///
/// # Errors
///
/// The reason the directive reports `region_invalid`.
pub fn include_region(
    text: &str,
    name: &str,
    options: &RegionOptions,
) -> Result<Region, RegionError> {
    let code = options.code;
    let source = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let markers = marker_lines(source, code);
    let range = lines::region_scan(markers.iter().map(|m| (m.index, m.line)), name, code, |_| false)?;
    // The opener and the closer are marker lines, so their offsets are at hand.
    let at = |index: usize| {
        markers
            .binary_search_by_key(&index, |m| m.index)
            .ok()
            .and_then(|i| markers.get(i))
    };
    let from = range.from.checked_sub(1).and_then(at).map_or(0, |m| m.next);
    let to = at(range.to).map_or(source.len(), |m| m.start);
    let body = source.get(from..to).unwrap_or("");
    let text = if code {
        payload(body)
    } else {
        body.to_owned()
    };
    Ok(Region {
        text,
        start: range.from + 1,
        end: range.to,
    })
}

/// A line that may hold a marker: its 0-based index, its text without the
/// ending (C2-B-010), its start and where the line after it starts.
struct MarkerLine<'s> {
    index: usize,
    line: &'s str,
    start: usize,
    next: usize,
}

fn marker_lines(source: &str, code: bool) -> Vec<MarkerLine<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while start < source.len() {
        let rest = source.get(start..).unwrap_or("");
        let (line, next) = match rest.find('\n') {
            Some(lf) => {
                let raw = rest.get(..lf).unwrap_or("");
                (raw.strip_suffix('\r').unwrap_or(raw), start + lf + 1)
            }
            None => (rest, source.len()),
        };
        if lines::possible_marker(line, code) {
            out.push(MarkerLine {
                index,
                line,
                start,
                next,
            });
        }
        start = next;
        index += 1;
    }
    out
}

/// C2-N-043: one line feed after each line; a lone CR stays content (C2-B-010).
fn payload(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    for line in body.split_inclusive('\n') {
        let line = line
            .strip_suffix('\n')
            .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l));
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// C2-N-037, C2-N-046: the byte span of a region's content lines and the
/// number of lines before it, read as the expansion reads them; `table` is
/// the record separator of a table include, whose quoted fields hold no marker.
pub(crate) fn region_span(
    text: &str,
    name: &str,
    code: bool,
    table: Option<char>,
) -> Option<(usize, usize, usize)> {
    let lines = lines::file_lines(text);
    let quoted = table.map_or_else(Vec::new, |sep| code::quoted_by(text, &lines, sep));
    let skip = |i: usize| quoted.get(i).copied().unwrap_or(false);
    let range = lines::region_range(text, &lines, name, code, &skip).ok()?;
    let start = lines.starts.get(range.from).copied()?;
    let end = match range.to.checked_sub(1) {
        Some(last) if range.to > range.from => lines.nexts.get(last).copied()?,
        _ => start,
    };
    Some((start, end, range.from))
}

use crate::api::deep_view::{is_away, on_caller};
use std::sync::Arc;

/// C2-N-007: the error causes a resolver returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Cause {
    /// `not-found`.
    NotFound,
    /// `outside-root`.
    OutsideRoot,
    /// `unreadable`.
    Unreadable,
    /// `non-text`.
    NonText,
}

impl Cause {
    /// The name of the cause in `data/includes.json`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::NotFound => "not-found",
            Self::OutsideRoot => "outside-root",
            Self::Unreadable => "unreadable",
            Self::NonText => "non-text",
        }
    }
}

/// C2-N-007: what a resolver receives for one directive.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Request<'r> {
    /// The decoded path of the directive (C2-B-202).
    pub path: &'r str,
    /// The section name of the directive, if it names one.
    pub section: Option<&'r str>,
    /// The decoded valid options (C2-A-181), an object.
    pub options: crate::api::ast::IncludeOptions,
    /// The id of the including file; `None` for a top-level document without one.
    pub from: Option<&'r str>,
}

impl<'r> Request<'r> {
    /// One include directive request passed to a resolver.
    #[must_use]
    pub fn new(
        path: &'r str,
        section: Option<&'r str>,
        options: &'r serde_json::Value,
        from: Option<&'r str>,
    ) -> Self {
        Self {
            path,
            section,
            options: serde_json::from_value(options.clone()).unwrap_or_default(),
            from,
        }
    }

    /// Builds a request with decoded include options.
    #[must_use]
    pub fn with_options(
        path: &'r str,
        section: Option<&'r str>,
        options: crate::api::ast::IncludeOptions,
        from: Option<&'r str>,
    ) -> Self {
        Self { path, section, options, from }
    }
}

/// C2-N-007, C2-N-008: what a resolver answers for one directive.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct IncludeAnswer {
    /// The whole target as bytes.
    pub text: Vec<u8>,
    /// The id of the target (C2-N-009).
    pub id: String,
}

impl IncludeAnswer {
    /// The answer of a target's bytes and id.
    pub fn new(text: impl Into<Vec<u8>>, id: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            id: id.into(),
        }
    }
}

/// C2-N-007, C2-N-008: the answer for a directive, or a cause.
pub type Resolver = Arc<dyn Fn(&Request<'_>) -> Result<IncludeAnswer, Cause> + Send + Sync>;

/// Asks the resolver, on the thread that called the engine.
fn resolve(resolver: &Resolver, request: &Request<'_>) -> Result<IncludeAnswer, Cause> {
    if !is_away() {
        return resolver(request);
    }
    let resolver = Arc::clone(resolver);
    let path = request.path.to_string();
    let section = request.section.map(str::to_string);
    let from = request.from.map(str::to_string);
    let options = request.options.clone();
    on_caller(move || {
        let request = Request::with_options(&path, section.as_deref(), options, from.as_deref());
        resolver(&request)
    })
}

/// The value of the `includes` option (C2-N-003).
#[derive(Clone)]
#[non_exhaustive]
pub struct Includes {
    /// Reads the file of each include.
    pub resolver: Resolver,
    /// C2-N-066: the id of the top-level document, which a cycle can return to.
    pub file: Option<String>,
    /// C2-N-064: lowered, never raised, past `include_depth`.
    pub depth: usize,
    /// C2-N-065: lowered, never raised, past `include_bytes`.
    pub bytes: usize,
    /// C2-N-067: how many includes one expansion tests, refused ones too;
    /// lowered, never raised, past `include_count`.
    pub count: usize,
}

impl Includes {
    /// A resolver with the limits of `data/limits.json`.
    #[must_use]
    pub fn new(resolver: Resolver) -> Self {
        Self {
            resolver,
            file: None,
            depth: crate::tables::INCLUDE_DEPTH,
            bytes: crate::tables::INCLUDE_BYTES,
            count: crate::tables::INCLUDE_COUNT,
        }
    }

    fn depth_limit(&self) -> usize {
        self.depth.min(crate::tables::INCLUDE_DEPTH)
    }

    fn bytes_limit(&self) -> usize {
        self.bytes.min(crate::tables::INCLUDE_BYTES)
    }

    fn count_limit(&self) -> usize {
        self.count.min(crate::tables::INCLUDE_COUNT)
    }
}

impl std::fmt::Debug for Includes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Includes")
            .field("file", &self.file)
            .field("depth", &self.depth)
            .field("bytes", &self.bytes)
            .field("count", &self.count)
            .finish_non_exhaustive()
    }
}

/// One dependency of a document (C2-N-083): the path as written, the
/// including file, and the id when the file was read.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Dependency {
    /// The path as the directive writes it.
    pub path: String,
    /// The id of the including file; `None` for the top-level document.
    pub from: Option<String>,
    /// The id of the file read, `None` when the include was not read.
    pub file: Option<String>,
}

/// C2-N-083: the include nodes of an expanded tree in tree order; `top` is
/// the id of the top-level document.
pub(crate) fn dependencies(nodes: &[Node<'_>], from: Option<&str>, out: &mut Vec<Dependency>) {
    let mut walk = Walk::new(nodes, from);
    while let Some((n, from)) = walk.next() {
        if let Node::Include(i) = n {
            out.push(Dependency {
                path: i.path.to_string(),
                from: from.map(str::to_string),
                file: i.file.map(str::to_string),
            });
            walk.list(i.children.as_deref().unwrap_or_default(), i.file);
        } else if holds_lists(n) {
            walk.enter(n, View::Fields, &from);
        }
    }
}

/// Whether an include can stand below `n`.
fn holds_lists(n: &Node<'_>) -> bool {
    expand::holds_blocks(n) || matches!(n, Node::List(_) | Node::DefinitionList(_))
}

use crate::Arena;
use crate::ast::preorder::{self, View, Walk};
use crate::ast::{Document, Node};
use crate::snippet::origin::{self, Kept, Origin};

pub(crate) fn take<'a>(n: &mut Node<'a>, arena: &'a Arena) -> Node<'a> {
    std::mem::replace(
        n,
        Node::SoftBreak(arena.alloc(crate::ast::SoftBreak::default())),
    )
}

/// Retain file ownership when a callback renders a resolved slot (C2-N-054).
pub(crate) fn content_files<'a>(
    doc: &mut Document<'a>,
    opts: &crate::RenderOptions,
    arena: &'a Arena,
) -> Option<crate::resolve::files::Files<'a>> {
    if !has_expanded(doc.children) {
        return None;
    }
    let mut files = crate::resolve::files::Files::build(doc, std::collections::HashMap::new());
    if matches!(opts.profile, crate::options::Profile::Full | crate::options::Profile::Article) {
        files.flat = flatten(doc, arena);
    }
    Some(files)
}

/// C2-N-075: an expanded include renders its children in its place, so the
/// rules that read the blocks of a container read them there. Returns where
/// the items of each list it built stand in the tree (C2-A-173).
pub(crate) fn flatten<'a>(doc: &mut Document<'a>, arena: &'a Arena) -> Kept {
    let mut kept = Kept::default();
    if let Some(new) = flatten_list(doc.children, arena, &mut kept) {
        doc.children = new;
    }
    let mut open = vec![&mut *doc.children];
    while let Some(nodes) = open.pop() {
        for n in nodes.iter_mut() {
            flatten_node(n, arena, &mut kept, &mut open);
        }
    }
    kept
}

/// The list with the children of its expanded includes in their place, `None` where it holds none. Only includes
/// that stand directly in an include recurse, one level for each file of the chain.
fn flatten_list<'a>(
    nodes: &mut [Node<'a>],
    arena: &'a Arena,
    kept: &mut Kept,
) -> Option<&'a mut [Node<'a>]> {
    let mut any = false;
    for n in nodes.iter_mut() {
        if let Node::Include(i) = n
            && let Some(children) = i.children.as_deref_mut()
        {
            any = true;
            if let Some(new) = flatten_list(children, arena, kept) {
                i.children = Some(new);
            }
        }
    }
    if !any {
        return None;
    }
    // A list the snippet expansion built keeps its own origins.
    let before = crate::snippet::expand::with_side(|side| {
        side.and_then(|side| side.kept.get(nodes)).map(|origins| {
            (0..origins.len()).filter_map(|index| origins.get(index)).collect::<Vec<Origin>>()
        })
    });
    let from = origin::key(nodes);
    let mut out = Vec::with_capacity(nodes.len());
    let mut origins = Vec::with_capacity(nodes.len());
    for (index, n) in nodes.iter_mut().enumerate() {
        let own = before
            .as_ref()
            .and_then(|b| b.get(index).copied())
            .unwrap_or(Origin::Authored(index));
        match n {
            Node::Include(i) if i.children.is_some() => {
                let kids = i.children.take().unwrap_or_default();
                let list = origin::key(kids);
                origins.extend((0..kids.len()).map(|k| Origin::Included {
                    from,
                    at: index,
                    list,
                    k,
                }));
                out.extend(kids.iter_mut().map(|k| take(k, arena)));
            }
            _ => {
                out.push(take(n, arena));
                origins.push(own);
            }
        }
    }
    let new = arena.nodes(&mut out);
    kept.set(new, origins);
    Some(new)
}

/// Flattens the lists of a node and leaves the blocks they hold in `open`: a chain of includes nests past the depth
/// of one file, and the host sizes the stack on WASM.
fn flatten_node<'r, 'a>(
    n: &'r mut Node<'a>,
    arena: &'a Arena,
    kept: &mut Kept,
    open: &mut Vec<&'r mut [Node<'a>]>,
) {
    if matches!(n, Node::List(_) | Node::DefinitionList(_)) {
        open.extend(n.children_mut());
        return;
    }
    if !expand::holds_blocks(n) {
        return;
    }
    // C2-N-075 applies to the fallback, including after a renderer fails.
    // Keep slot boundaries until the callback has indexed their files.
    if let Node::BlockExtension(ext) = n
        && let Some(new) = flatten_list(ext.fallback, arena, kept)
    {
        ext.fallback = new;
    }
    let new = n.children_mut().and_then(|c| flatten_list(c, arena, kept));
    if let Some(new) = new {
        n.set_children(new);
    }
    if let Node::BlockExtension(ext) = n {
        open.push(ext.children);
        open.push(ext.fallback);
    } else {
        open.extend(n.children_mut());
    }
}

/// The include a loss names.
#[derive(Debug, Clone)]
pub(crate) struct Place {
    /// The included file the directive stands in, `None` at the top level.
    pub file: Option<String>,
    pub path: String,
    pub pos: Option<crate::ast::Pos>,
}

/// Whether an include of the tree was expanded. A claimed body can hold one in a slot alone.
pub(crate) fn has_expanded(nodes: &[Node<'_>]) -> bool {
    let mut open: Vec<&Node<'_>> = nodes.iter().collect();
    while let Some(n) = open.pop() {
        match n {
            Node::Include(i) if i.children.is_some() => return true,
            _ if expand::holds_blocks(n)
                || matches!(n, Node::List(_) | Node::DefinitionList(_)) =>
            {
                n.for_each_child(&mut |c| open.push(c));
                if let Node::BlockExtension(e) = n {
                    let slots = e.slots.as_deref().unwrap_or_default();
                    open.extend(slots.iter().flat_map(|slot| &*slot.nodes));
                }
            }
            _ => {}
        }
    }
    false
}

/// Collects the address of each extension with an expanded include below a named slot, which
/// [`flatten`] leaves in place. Returns whether `nodes` hold an expanded include.
pub(crate) fn in_slots(nodes: &[Node<'_>], out: &mut crate::hash::AddrSet<usize>) -> bool {
    // The extensions with a slot above the node being read: each with the one around it.
    let mut holders: Vec<(usize, Option<usize>)> = Vec::new();
    let mut found = false;
    let mut walk = Walk::new(nodes, None);
    while let Some((n, holder)) = walk.next() {
        let slots = match n {
            Node::BlockExtension(e) => e.slots.as_deref(),
            Node::InlineExtension(e) => e.slots.as_deref(),
            _ => None,
        };
        if let Some(slots) = slots {
            holders.push((crate::resolve::order::addr(n), holder));
            let inner = holders.len().checked_sub(1);
            for slot in slots {
                walk.list(slot.nodes, inner);
            }
        } else if matches!(n, Node::Include(i) if i.children.is_some()) {
            found = true;
            let mut at = holder;
            // A holder that is in `out` put those around it there too.
            while let Some((addr, outer)) = at.and_then(|at| holders.get(at))
                && out.insert(*addr)
            {
                at = *outer;
            }
        }
        walk.enter(n, View::Fields, &holder);
    }
    found
}

fn is_restored(n: &Node<'_>) -> bool {
    use crate::resolve::files::{RESTORED, copy_number};
    matches!(n, Node::Include(_)) && copy_number(n.data(), RESTORED).is_some()
}

/// Takes the includes out that were only there to resolve snippet copies (C2-N-092).
pub(crate) fn drop_restored(doc: &mut Document<'_>) {
    fn others<'a>(list: &'a mut [Node<'a>]) -> &'a mut [Node<'a>] {
        let mut kept = list.len();
        for at in (0..list.len()).rev() {
            if list.get(at).is_some_and(is_restored)
                && let Some(rest) = list.get_mut(at..kept)
            {
                rest.rotate_left(1);
                kept -= 1;
            }
        }
        list.split_at_mut(kept).0
    }
    doc.children = others(std::mem::take(&mut doc.children));
    preorder::visit_mut(doc.children, View::All, |n| {
        if let Node::Include(include) = n
            && let Some(children) = include.children.take()
        {
            include.children = Some(others(children));
        }
        true
    });
}

/// C2-N-079: the place of each expanded include that no expanded include
/// holds, for the `include-expanded-roundtrip` the render reports.
pub(crate) fn expanded(nodes: &[Node<'_>]) -> Vec<Place> {
    let mut out = Vec::new();
    preorder::visit(nodes, View::Fields, |n| {
        let Node::Include(i) = n else {
            return holds_lists(n);
        };
        if i.children.is_some() && !is_restored(n) {
            out.push(Place {
                file: None,
                path: i.path.to_string(),
                pos: i.pos,
            });
        }
        false
    });
    out
}

/// C2-N-019 for an owned include built from the arena, whose parsed nodes carry no file:
/// its expanded children carry its `file`. Converted bottom-up, so a nested
/// include has already stamped its own file and only unset ones are filled.
pub(crate) fn stamped_include(
    mut include: crate::ast::owned::Include,
) -> Box<crate::ast::owned::Include> {
    if let (Some(file), Some(children)) = (&include.file, &mut include.children) {
        for child in children.iter_mut() {
            stamp_owned(child, file);
        }
    }
    Box::new(include)
}

/// The nodes wait in a list: an include can hold the files of a whole chain.
fn stamp_owned(node: &mut crate::ast::owned::Node, file: &crate::ast::owned::Str) {
    let mut open = vec![std::slice::from_mut(node)];
    while let Some(nodes) = open.pop() {
        for node in nodes {
            if let Some(Some(pos)) = node.pos_slot()
                && pos.file.is_none()
            {
                pos.file = Some(file.clone());
            }
            node.lend_slots_mut(&mut |slot| match slot {
                crate::ast::owned::SlotMut::List(nodes) => open.push(nodes),
                crate::ast::owned::SlotMut::One(n) => open.push(std::slice::from_mut(n)),
                _ => {}
            });
        }
    }
}

/// C2-N-019: every positioned node an included file produced carries `pos.file`. The values wait in a list, as the
/// tree of a chain of includes nests past the depth of one file.
pub(crate) fn stamp_files(v: &mut serde_json::Value) {
    use serde_json::Value;
    let mut open: Vec<(&mut Value, Option<std::rc::Rc<str>>)> = vec![(v, None)];
    while let Some((v, file)) = open.pop() {
        match v {
            Value::Object(m) => {
                if let (Some(f), Some(Value::Object(p))) = (&file, m.get_mut("pos")) {
                    p.insert("file".into(), (**f).into());
                }
                let inner = (m.get("type").and_then(Value::as_str) == Some("include"))
                    .then(|| m.get("file").and_then(Value::as_str).map(std::rc::Rc::from))
                    .flatten();
                for (k, c) in m.iter_mut() {
                    if k == "pos" || !(c.is_object() || c.is_array()) {
                        continue;
                    }
                    let f = if k == "children" && inner.is_some() {
                        &inner
                    } else {
                        &file
                    };
                    open.push((c, f.clone()));
                }
            }
            Value::Array(a) => open.extend(a.iter_mut().map(|c| (c, file.clone()))),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{flatten, shift, stamp_files};
    use crate::Arena;
    use crate::ast::{BlockQuote, Document, Heading, Include, Node};

    const LEVELS: usize = 10_000;

    /// Block quotes in block quotes with an include on every hundredth level and a heading in the innermost.
    fn chain<'a>(arena: &'a Arena, shift: &'a serde_json::Value) -> Document<'a> {
        let heading = Heading {
            level: 1,
            ..Default::default()
        };
        let mut nodes = arena.one(Node::Heading(arena.alloc(heading)));
        for level in 0..LEVELS {
            let node = if level % 100 == 0 {
                Node::Include(arena.alloc(Include {
                    children: Some(nodes),
                    options: (level == 0).then_some(shift),
                    ..Default::default()
                }))
            } else {
                Node::BlockQuote(arena.alloc(BlockQuote {
                    children: nodes,
                    ..Default::default()
                }))
            };
            nodes = arena.one(node);
        }
        Document {
            children: nodes,
            ..Default::default()
        }
    }

    #[test]
    fn walks_of_a_chain_take_none_of_the_stack() {
        let thread = std::thread::Builder::new().stack_size(1 << 18);
        let run = thread.spawn(|| {
            let by = serde_json::json!({ "shift": 2 });
            let arena = Arena::new();
            let mut doc = chain(&arena, &by);
            shift::apply(doc.children, &mut Vec::new());
            assert!(!crate::snippet::expand::holds_use(doc.children));
            assert!(super::has_expanded(doc.children));
            flatten(&mut doc, &arena);
            assert!(!super::has_expanded(doc.children));
            crate::heading_shift::apply(doc.children, 1);
            let (mut quotes, mut level) = (0, 0);
            let mut nodes: &[Node<'_>] = doc.children;
            while let [node] = nodes {
                quotes += usize::from(matches!(node, Node::BlockQuote(_)));
                if let Node::Heading(h) = node {
                    level = h.level;
                }
                assert!(!matches!(node, Node::Include(_)));
                nodes = node.children().unwrap_or_default();
            }
            (quotes, level)
        });
        let found = run.ok().and_then(|t| t.join().ok());
        assert_eq!(found, Some((LEVELS - LEVELS / 100, 4)));
    }

    #[test]
    fn an_included_node_names_the_innermost_file() {
        let mut v = serde_json::json!({ "type": "document", "pos": {}, "children": [
            { "type": "include", "file": "a", "pos": {}, "children": [
                { "type": "x", "pos": {}, "children": [
                    { "type": "include", "file": "b", "pos": {}, "children": [{ "type": "y", "pos": {} }],
                      "caption": { "type": "caption", "pos": {} } }
                ] }
            ] }
        ] });
        stamp_files(&mut v);
        let file = |at: &str| v.pointer(&format!("{at}/pos/file")).and_then(serde_json::Value::as_str);
        assert_eq!(file(""), None);
        assert_eq!(file("/children/0"), None);
        let x = "/children/0/children/0";
        assert_eq!(file(x), Some("a"));
        assert_eq!(file(&format!("{x}/children/0")), Some("a"));
        assert_eq!(file(&format!("{x}/children/0/caption")), Some("a"));
        assert_eq!(file(&format!("{x}/children/0/children/0")), Some("b"));
    }
}
