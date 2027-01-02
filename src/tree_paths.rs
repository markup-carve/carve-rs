//! RFC 6901 paths of render findings (C2-A-173). The path points into the
//! authored tree: a list the snippet expansion rebuilt is walked through the
//! origins it kept, and a copied node is placed at the definition node it
//! came from (C2-N-093).

mod definition;

use crate::ast::{self, ExtensionSlot};
use crate::hash::AddrMap;
use crate::html::{OwnSource, TreeParts};
use crate::snippet::origin::{Kept, Origin, UseSite};
use std::collections::{HashMap, HashSet};

/// One step of a path: a field name with its slash, or an index.
#[derive(Clone, Copy)]
enum Seg<'a> {
    Name(&'static str),
    /// The name of an extension slot.
    Slot(&'a str),
    Index(usize),
}

/// The step above the first step of a path.
const TOP: usize = usize::MAX;

/// Every step a walk made, each below the step at its first field. A walk
/// writes a string only for the places it reports.
#[derive(Default)]
struct Steps<'a>(Vec<(usize, Seg<'a>)>);

impl<'a> Steps<'a> {
    fn push(&mut self, up: usize, seg: Seg<'a>) -> usize {
        self.0.push((up, seg));
        self.0.len() - 1
    }

    fn path(&self, mut at: usize) -> String {
        let mut segs = Vec::new();
        while let Some(&(up, seg)) = self.0.get(at) {
            segs.push(seg);
            at = up;
        }
        let mut path = String::new();
        for seg in segs.into_iter().rev() {
            match seg {
                Seg::Name(name) => path.push_str(name),
                Seg::Slot(name) => {
                    path.push('/');
                    path.push_str(name);
                }
                Seg::Index(i) => {
                    path.push('/');
                    path.push_str(&i.to_string());
                }
            }
        }
        path
    }
}

/// A path below `anchor`: 0 for the document, else the payload address of the
/// snippet definition a copied node stands in.
#[derive(Clone, Copy)]
struct Place {
    anchor: usize,
    /// Whether the path is one of the definition in its core form (C2-X-022).
    core: bool,
    step: usize,
    /// The use a wrapper or spelled text stands in place of.
    used: Option<UseSite>,
}

/// The items a walk has still to visit, and the steps of their places.
#[derive(Default)]
struct Pending<'n, 'a> {
    items: Vec<PathItem<'n, 'a>>,
    steps: Steps<'a>,
}

impl<'n, 'a> Pending<'n, 'a> {
    fn place(&mut self, at: &Place, seg: Seg<'a>) -> Place {
        Place {
            anchor: at.anchor,
            core: at.core,
            step: self.steps.push(at.step, seg),
            used: None,
        }
    }

    fn list(&mut self, nodes: &'n [ast::Node<'a>], at: &Place, name: &'static str) {
        let place = self.place(at, Seg::Name(name));
        self.items.push(PathItem::Array(nodes, place));
    }

    fn slots(&mut self, slots: Option<&'n [ExtensionSlot<'a>]>, at: &Place) {
        for slot in slots.unwrap_or_default() {
            let named = self.place(at, Seg::Name("/slots"));
            let place = self.place(&named, Seg::Slot(slot.name));
            self.items.push(PathItem::Array(slot.nodes, place));
        }
    }

    fn one(&mut self, node: &'n ast::Node<'a>, at: &Place, name: &'static str) {
        let place = self.place(at, Seg::Name(name));
        self.items.push(PathItem::One(node, place));
    }
}

/// The authored node a finding on a node of the render's tree is located at (C2-N-093).
pub(crate) enum StandIn<'n, 'a> {
    /// The node is authored.
    Itself,
    /// A wrapper or spelled text in place of the use at this position, in this file.
    Use {
        pos: Option<ast::Pos>,
        file: Option<String>,
    },
    /// A copied node stands in for this node of its definition.
    Node(&'n ast::Node<'a>),
}

/// The tree path of a node and the authored node it stands in.
pub(crate) struct Located<'n, 'a> {
    pub path: String,
    pub stand_in: StandIn<'n, 'a>,
}

impl<'a> Located<'_, 'a> {
    /// The range and the file of the authored node, `None` where the node is authored itself.
    fn moved(
        &self,
        file_of: &impl Fn(&ast::Node<'a>) -> Option<String>,
    ) -> Option<(Option<ast::Pos>, Option<String>)> {
        match &self.stand_in {
            StandIn::Itself => None,
            StandIn::Use { pos, file } => Some((*pos, file.clone())),
            StandIn::Node(node) => Some((node.pos().copied(), file_of(node))),
        }
    }
}

enum PathItem<'n, 'a> {
    Array(&'n [ast::Node<'a>], Place),
    One(&'n ast::Node<'a>, Place),
}

fn secondary_node_paths<'n, 'a>(
    node: &'n ast::Node<'a>,
    path: &Place,
    pending: &mut Pending<'n, 'a>,
) {
    match node {
        ast::Node::Admonition(e) => {
            if let Some(title) = e.title.as_deref() {
                pending.list(title, path, "/title");
            }
        }
        ast::Node::BlockExtension(e) => {
            pending.slots(e.slots.as_deref(), path);
            pending.list(e.fallback, path, "/fallback");
        }
        ast::Node::InlineExtension(e) => {
            pending.slots(e.slots.as_deref(), path);
            if let Some(fallback) = e.fallback.as_deref() {
                pending.list(fallback, path, "/fallback");
            }
        }
        ast::Node::BlockQuote(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.one(caption, path, "/caption");
            }
        }
        ast::Node::Caption(e) => {
            if let Some(short) = e.short.as_deref() {
                pending.list(short, path, "/short");
            }
        }
        _ => secondary_node_paths_middle(node, path, pending),
    }
}

fn secondary_node_paths_middle<'n, 'a>(
    node: &'n ast::Node<'a>,
    path: &Place,
    pending: &mut Pending<'n, 'a>,
) {
    match node {
        ast::Node::Citation(e) => {
            if let Some(prefix) = e.prefix.as_deref() {
                pending.list(prefix, path, "/prefix");
            }
            if let Some(suffix) = e.suffix.as_deref() {
                pending.list(suffix, path, "/suffix");
            }
        }
        ast::Node::CodeBlock(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.one(caption, path, "/caption");
            }
            if let Some(title) = e.title.as_deref() {
                pending.list(title, path, "/title");
            }
        }
        ast::Node::Directive(e) => {
            if let Some(title) = e.title.as_deref() {
                pending.list(title, path, "/title");
            }
        }
        ast::Node::Div(e) => {
            if let Some(title) = e.title.as_deref() {
                pending.list(title, path, "/title");
            }
        }
        _ => secondary_node_paths_tail(node, path, pending),
    }
}

fn secondary_node_paths_tail<'n, 'a>(
    node: &'n ast::Node<'a>,
    path: &Place,
    pending: &mut Pending<'n, 'a>,
) {
    match node {
        ast::Node::FigureGroup(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.one(caption, path, "/caption");
            }
        }
        ast::Node::Image(e) => {
            if let Some(description) = e.long_description.as_deref() {
                pending.list(description, path, "/longDescription");
            }
        }
        ast::Node::Include(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.one(caption, path, "/caption");
            }
        }
        ast::Node::Paragraph(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.one(caption, path, "/caption");
            }
        }
        ast::Node::Ruby(e) => pending.list(e.pairs, path, "/pairs"),
        ast::Node::RubyPair(e) => {
            pending.list(e.base, path, "/base");
            pending.list(e.annotation, path, "/annotation");
        }
        ast::Node::Table(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.one(caption, path, "/caption");
            }
            pending.list(e.columns, path, "/columns");
        }
        _ => {}
    }
}

/// The paths of the `targets` nodes, keyed by their slot address.
pub(crate) fn node_paths(
    nodes: &[ast::Node<'_>],
    targets: &HashSet<usize>,
    files: Option<&crate::resolve::files::Files<'_>>,
) -> HashMap<usize, String> {
    let flat = files.map(|files| &files.flat);
    locate(nodes, targets, crate::resolve::order::addr, flat)
        .into_iter()
        .map(|(addr, located)| (addr, located.path))
        .collect()
}

/// [`node_paths`] with the targets named by `key`.
pub(crate) fn node_paths_by<'a>(
    nodes: &[ast::Node<'a>],
    targets: &HashSet<usize>,
    key: impl Fn(&ast::Node<'a>) -> usize,
) -> HashMap<usize, String> {
    locate(nodes, targets, key, None)
        .into_iter()
        .map(|(addr, located)| (addr, located.path))
        .collect()
}

#[cfg(test)]
thread_local! {
    static PATH_WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Where each of the `targets` nodes stands in the authored tree of the running
/// render; `flat` holds the origins of the lists an include flattening built.
pub(crate) fn locate<'n, 'a>(
    nodes: &'n [ast::Node<'a>],
    targets: &HashSet<usize>,
    key: impl Fn(&ast::Node<'a>) -> usize,
    flat: Option<&Kept>,
) -> HashMap<usize, Located<'n, 'a>> {
    if targets.is_empty() {
        return HashMap::new();
    }
    #[cfg(test)]
    PATH_WALKS.with(|count| count.set(count.get() + 1));
    crate::snippet::expand::with_side(|side| {
        let kept = side.map(|side| &side.kept).filter(|kept| !kept.is_empty());
        let mut walk = Walk::new(kept);
        walk.flat = flat.filter(|flat| !flat.is_empty());
        walk.run(nodes, targets, &key)
    })
}

struct Walk<'k, 'n, 'a> {
    kept: Option<&'k Kept>,
    flat: Option<&'k Kept>,
    /// Each authored definition and its place, by payload address.
    definitions: AddrMap<usize, (Place, &'n ast::Node<'a>)>,
}

impl<'k, 'n, 'a> Walk<'k, 'n, 'a> {
    fn new(kept: Option<&'k Kept>) -> Self {
        Self {
            kept,
            flat: None,
            definitions: AddrMap::default(),
        }
    }

    /// One walk; without copies it stops once every target has its place.
    fn run(
        mut self,
        nodes: &'n [ast::Node<'a>],
        targets: &HashSet<usize>,
        key: &impl Fn(&ast::Node<'a>) -> usize,
    ) -> HashMap<usize, Located<'n, 'a>> {
        use PathItem::{Array, One};
        let mut found: HashMap<usize, Place> = HashMap::new();
        let mut pending = Pending::default();
        let top = Place {
            anchor: 0,
            core: false,
            step: TOP,
            used: None,
        };
        pending.list(nodes, &top, "/children");
        while let Some(item) = pending.items.pop() {
            match item {
                Array(nodes, prefix) => self.items(nodes, &prefix, &mut pending),
                One(node, place) => {
                    let addr = key(node);
                    if targets.contains(&addr) {
                        found.entry(addr).or_insert(place);
                        if self.kept.is_none()
                            && self.flat.is_none()
                            && found.len() == targets.len()
                        {
                            break;
                        }
                    }
                    if self.kept.is_some()
                        && place.anchor == 0
                        && matches!(node, ast::Node::SnippetDefinition(_))
                    {
                        self.definitions
                            .entry(node.payload_addr())
                            .or_insert((place, node));
                    }
                    if let Some(children) = node.children() {
                        pending.list(children, &place, "/children");
                    }
                    secondary_node_paths(node, &place, &mut pending);
                }
            }
        }
        let referenced: HashSet<(usize, bool)> = found
            .values()
            .map(|place| (place.anchor, place.core))
            .filter(|(anchor, _)| *anchor != 0)
            .collect();
        let indexed: HashMap<_, _> = referenced
            .into_iter()
            .filter_map(|(anchor, core)| {
                let (_, node) = self.definitions.get(&anchor)?;
                Some(((anchor, core), definition::index(node, core)))
            })
            .collect();
        found
            .into_iter()
            .filter_map(|(addr, place)| {
                self.resolve(place, &pending.steps, &indexed)
                    .map(|located| (addr, located))
            })
            .collect()
    }

    fn items(&self, nodes: &'n [ast::Node<'a>], prefix: &Place, pending: &mut Pending<'n, 'a>) {
        let origins = (!nodes.is_empty())
            .then(|| self.origins(crate::snippet::origin::key(nodes)))
            .flatten();
        for (i, node) in nodes.iter().enumerate().rev() {
            let origin = origins
                .and_then(|o| o.get(i))
                .unwrap_or(Origin::Authored(i));
            let place = self.place(prefix, origin, pending);
            pending.items.push(PathItem::One(node, place));
        }
    }

    /// The origins of the list at address `list`, from the include flattening or the expansion.
    fn origins(&self, list: usize) -> Option<&'k crate::snippet::origin::ListOrigins> {
        self.flat
            .and_then(|flat| flat.at(list))
            .or_else(|| self.kept.and_then(|kept| kept.at(list)))
    }

    /// The place of an item of a list at `prefix` that came from `origin`.
    fn place(&self, prefix: &Place, origin: Origin, pending: &mut Pending<'n, 'a>) -> Place {
        match origin {
            Origin::Authored(j) => pending.place(prefix, Seg::Index(j)),
            Origin::Used { index, site } => {
                let mut place = pending.place(prefix, Seg::Index(index));
                place.used = Some(site);
                place
            }
            Origin::Copied { def, k, core } => {
                let definition = Place {
                    anchor: def,
                    core,
                    step: TOP,
                    used: None,
                };
                let children = pending.place(&definition, Seg::Name("/children"));
                pending.place(&children, Seg::Index(k))
            }
            Origin::Included { from, at, list, k } => {
                let origin_of = |list: usize, i: usize| {
                    self.origins(list)
                        .and_then(|o| o.get(i))
                        .unwrap_or(Origin::Authored(i))
                };
                let include = self.place(prefix, origin_of(from, at), pending);
                let children = pending.place(&include, Seg::Name("/children"));
                self.place(&children, origin_of(list, k), pending)
            }
        }
    }

    /// The place of `place` from the document; none for a definition the walk did not meet.
    fn resolve(
        &self,
        place: Place,
        steps: &Steps<'_>,
        indexed: &HashMap<(usize, bool), definition::Index<'n, 'a>>,
    ) -> Option<Located<'n, 'a>> {
        let path = steps.path(place.step);
        if place.anchor == 0 {
            let stand_in = place.used.map_or(StandIn::Itself, |site| StandIn::Use {
                pos: site.pos,
                file: site
                    .file
                    .and_then(|at| self.kept.and_then(|kept| kept.file(at)))
                    .map(str::to_string),
            });
            return Some(Located { path, stand_in });
        }
        let (at, _) = self.definitions.get(&place.anchor)?;
        // Content read from a source record has no authored node, so the extension stands for it.
        let entry = indexed.get(&(place.anchor, place.core)).and_then(|nodes| {
            std::iter::successors(Some(path.as_str()), |at| parent(at)).find_map(|at| nodes.get(at))
        });
        let (path, stand_in) = match entry {
            Some((authored, node)) => (authored.as_str(), StandIn::Node(node)),
            None => (path.as_str(), StandIn::Itself),
        };
        Some(Located {
            path: format!("{}{path}", steps.path(at.step)),
            stand_in,
        })
    }
}

/// C2-A-173: the tree paths of the render losses that name a node of `nodes`;
/// a loss on a copy or in place of a use takes the position of what it stands in.
pub(crate) fn locate_losses(
    nodes: &[ast::Node<'_>],
    losses: &mut crate::html::LossDetails,
    files: Option<&crate::resolve::files::Files<'_>>,
) {
    let targets: HashSet<usize> = losses
        .destinations
        .iter()
        .filter_map(|loss| loss.site.as_ref().map(|(addr, _)| *addr))
        .chain(losses.profiles.iter().map(|loss| loss.site))
        .chain(losses.carriers.iter().filter_map(|loss| loss.site))
        .chain(losses.raws.iter().map(|loss| loss.site))
        .chain(losses.extensions.iter().map(|loss| loss.site))
        .collect();
    let found = locate(
        nodes,
        &targets,
        crate::resolve::order::addr,
        files.map(|files| &files.flat),
    );
    if found.is_empty() {
        return;
    }
    let file_of = |node: &ast::Node<'_>| {
        files
            .and_then(|files| node.pos().and_then(|pos| files.file_of_pos(pos)))
            .map(str::to_string)
    };
    for loss in &mut losses.profiles {
        let located = found.get(&loss.site);
        loss.path = located.map(|located| located.path.clone());
        if let Some((pos, file)) = located.and_then(|located| located.moved(&file_of)) {
            (loss.pos, loss.file) = (pos, file);
        }
    }
    locate_raws(&mut losses.raws, &found, &file_of);
    for loss in &mut losses.destinations {
        let Some((located, field)) = loss
            .site
            .as_ref()
            .and_then(|(addr, field)| found.get(addr).map(|l| (l, field)))
        else {
            continue;
        };
        loss.path = Some(format!("{}{field}", located.path));
        // A snippet copy changes the path of a use, never its definition.
        if loss.is_definition() {
            continue;
        }
        match located.stand_in {
            StandIn::Itself => {}
            StandIn::Use { pos, ref file } => {
                loss.pos = pos;
                loss.file.clone_from(file);
            }
            StandIn::Node(node) => {
                loss.pos = node.pos().copied();
                loss.origin.relocate(node);
                loss.file = file_of(node);
            }
        }
    }
    locate_extensions(&mut losses.extensions, &found, &file_of);
    for loss in &mut losses.carriers {
        let Some(located) = loss.site.and_then(|addr| found.get(&addr)) else {
            continue;
        };
        loss.path = Some(located.path.clone());
        if loss.is_definition {
            continue;
        }
        match located.stand_in {
            StandIn::Itself => {}
            StandIn::Use { pos, ref file } => {
                loss.pos = pos;
                loss.own = OwnSource::default();
                loss.file.clone_from(file);
            }
            StandIn::Node(node) => {
                loss.pos = node.pos().copied();
                loss.own = OwnSource::of(node);
                loss.file = file_of(node);
            }
        }
    }
}

fn locate_raws<'a>(
    losses: &mut [crate::html::RawLoss],
    found: &HashMap<usize, Located<'_, 'a>>,
    file_of: &impl Fn(&ast::Node<'a>) -> Option<String>,
) {
    for loss in losses {
        let located = found.get(&loss.site);
        loss.path = located.map(|located| located.path.clone());
        if let Some((pos, file)) = located.and_then(|located| located.moved(file_of)) {
            (loss.pos, loss.file) = (pos, file);
        }
    }
}

fn locate_extensions<'a>(
    losses: &mut [crate::html::ExtensionLoss],
    found: &HashMap<usize, Located<'_, 'a>>,
    file_of: &impl Fn(&ast::Node<'a>) -> Option<String>,
) {
    for loss in losses {
        if let Some((pos, file)) = found
            .get(&loss.site)
            .and_then(|located| located.moved(file_of))
        {
            (loss.pos, loss.file) = (pos, file);
        }
    }
}

pub(crate) fn render_paths(
    nodes: &[ast::Node<'_>],
    records: &TreeParts,
    files: Option<&crate::resolve::files::Files<'_>>,
) -> HashMap<usize, String> {
    let targets: std::collections::HashSet<usize> = records
        .extensions
        .iter()
        .map(|loss| loss.site)
        .chain(
            records
                .destinations
                .iter()
                .filter_map(|loss| loss.site.as_ref().map(|(target, _)| *target)),
        )
        .chain(records.carriers.iter().filter_map(|loss| loss.site))
        .chain(records.profiles.iter().map(|loss| loss.site))
        .chain(records.raws.iter().map(|loss| loss.site))
        .chain(records.derived)
        .chain(records.returned.iter().map(|(target, _)| *target))
        .filter(|target| *target < TreeParts::returned_site(records.returned.len()))
        .collect();
    let mut paths = node_paths(nodes, &targets, files);
    for (at, (target, below)) in records.returned.iter().enumerate() {
        if let Some(path) = paths.get(target).map(|path| format!("{path}{below}")) {
            paths.insert(TreeParts::returned_site(at), path);
        }
    }
    paths
}

/// The JSON pointer above `path`, none above a top-level field.
fn parent(path: &str) -> Option<&str> {
    path.rsplit_once('/')
        .map(|(above, _)| above)
        .filter(|above| !above.is_empty())
}

#[cfg(test)]
mod tests {
    use super::PATH_WALKS;
    use crate::api::{self, IncludeAnswer, Includes, RenderOptions};
    use std::sync::Arc;

    #[test]
    fn tree_and_html_only_calls_skip_diagnostic_path_walks() -> Result<(), api::Error> {
        let opts = RenderOptions {
            includes: Some(Includes::new(Arc::new(|request| {
                Ok(IncludeAnswer::new(
                    b"```\nx\n".to_vec(),
                    request.path.to_string(),
                ))
            }))),
            ..RenderOptions::default()
        };
        let source = "{#x}\na\n\n{#x}\nb\n\n{{ part.crv }}\n\n- ```\n  y\n";
        let parse = opts.parse_options();
        PATH_WALKS.set(0);
        let tree = api::parse(source, &parse)?;
        let html = api::render(source, &opts)?;
        assert_eq!(PATH_WALKS.get(), 0);

        let parsed = api::parse_with_diagnostics(source, &parse)?;
        let rendered = api::render_with_diagnostics(source, &opts)?;
        assert!(PATH_WALKS.get() > 0);
        assert_eq!(api::encode_tree(&tree), api::encode_tree(&parsed.tree));
        assert_eq!(html, rendered.html);
        for entries in [parsed.diagnostics, rendered.diagnostics] {
            for path in [
                "/children/1",
                "/children/2/children/0",
                "/children/3/children/0/children/0",
            ] {
                assert!(
                    entries.iter().any(|d| d.path.as_deref() == Some(path)),
                    "{entries:?}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn host_claims_are_independent_of_parse_path_collection() -> Result<(), api::Error> {
        let mut host = api::Carve::new();
        host.enable_standard(api::StandardExtension::Details, true)?;
        let source = "::: details \"Title\"\nbody\n:::\n\n```\nx\n";
        let opts = RenderOptions::default();
        let parse = opts.parse_options();
        PATH_WALKS.set(0);
        let tree = host.parse(source, &parse)?;
        let html = host.render(source, &opts)?;
        assert_eq!(PATH_WALKS.get(), 0);
        let parsed = host.parse_with_diagnostics(source, &parse)?;
        assert_eq!(api::encode_tree(&tree), api::encode_tree(&parsed.tree));
        assert_eq!(html, host.render_with_diagnostics(source, &opts)?.html);
        assert!(html.contains("<details"));
        assert_eq!(
            parsed.diagnostics.first().and_then(|d| d.path.as_deref()),
            Some("/children/1")
        );
        Ok(())
    }
}
