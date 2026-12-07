//! RFC 6901 paths of render findings (C2-A-173). The path points into the
//! authored tree: a list the snippet expansion rebuilt is walked through the
//! origins it kept, and a copied node is placed at the definition node it
//! came from (C2-N-093).

use crate::ast;
use crate::hash::AddrMap;
use crate::snippet::origin::{Kept, Origin, UseSite};
use std::collections::{HashMap, HashSet};

/// A path below `anchor`: 0 for the document, else the payload address of the
/// snippet definition a copied node stands in.
#[derive(Clone)]
struct Place {
    anchor: usize,
    path: String,
    /// The use a wrapper or spelled text stands in place of.
    used: Option<UseSite>,
}

impl Place {
    fn new(anchor: usize, path: String) -> Self {
        Self {
            anchor,
            path,
            used: None,
        }
    }

    fn at(&self, step: &str) -> Self {
        Self::new(self.anchor, format!("{}{step}", self.path))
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

enum PathItem<'n, 'a> {
    Array(&'n [ast::Node<'a>], Place),
    One(&'n ast::Node<'a>, Place),
}

fn secondary_node_paths<'n, 'a>(
    node: &'n ast::Node<'a>,
    path: &Place,
    pending: &mut Vec<PathItem<'n, 'a>>,
) {
    use PathItem::{Array, One};
    match node {
        ast::Node::Admonition(e) => {
            if let Some(title) = e.title.as_deref() {
                pending.push(Array(title, path.at("/title")));
            }
        }
        ast::Node::BlockExtension(e) => pending.push(Array(e.fallback, path.at("/fallback"))),
        ast::Node::InlineExtension(e) => {
            if let Some(fallback) = e.fallback.as_deref() {
                pending.push(Array(fallback, path.at("/fallback")));
            }
        }
        ast::Node::BlockQuote(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, path.at("/caption")));
            }
        }
        ast::Node::Caption(e) => {
            if let Some(short) = e.short.as_deref() {
                pending.push(Array(short, path.at("/short")));
            }
        }
        _ => secondary_node_paths_middle(node, path, pending),
    }
}

fn secondary_node_paths_middle<'n, 'a>(
    node: &'n ast::Node<'a>,
    path: &Place,
    pending: &mut Vec<PathItem<'n, 'a>>,
) {
    use PathItem::{Array, One};
    match node {
        ast::Node::Citation(e) => {
            if let Some(prefix) = e.prefix.as_deref() {
                pending.push(Array(prefix, path.at("/prefix")));
            }
            if let Some(suffix) = e.suffix.as_deref() {
                pending.push(Array(suffix, path.at("/suffix")));
            }
        }
        ast::Node::CodeBlock(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, path.at("/caption")));
            }
            if let Some(title) = e.title.as_deref() {
                pending.push(Array(title, path.at("/title")));
            }
        }
        ast::Node::Directive(e) => {
            if let Some(title) = e.title.as_deref() {
                pending.push(Array(title, path.at("/title")));
            }
        }
        ast::Node::Div(e) => {
            if let Some(title) = e.title.as_deref() {
                pending.push(Array(title, path.at("/title")));
            }
        }
        _ => secondary_node_paths_tail(node, path, pending),
    }
}

fn secondary_node_paths_tail<'n, 'a>(
    node: &'n ast::Node<'a>,
    path: &Place,
    pending: &mut Vec<PathItem<'n, 'a>>,
) {
    use PathItem::{Array, One};
    match node {
        ast::Node::FigureGroup(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, path.at("/caption")));
            }
        }
        ast::Node::Image(e) => {
            if let Some(description) = e.long_description.as_deref() {
                pending.push(Array(description, path.at("/longDescription")));
            }
        }
        ast::Node::Include(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, path.at("/caption")));
            }
        }
        ast::Node::Paragraph(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, path.at("/caption")));
            }
        }
        ast::Node::Ruby(e) => pending.push(Array(e.pairs, path.at("/pairs"))),
        ast::Node::RubyPair(e) => {
            pending.push(Array(e.base, path.at("/base")));
            pending.push(Array(e.annotation, path.at("/annotation")));
        }
        ast::Node::Table(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, path.at("/caption")));
            }
            pending.push(Array(e.columns, path.at("/columns")));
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
        let mut pending = vec![Array(nodes, Place::new(0, "/children".to_string()))];
        while let Some(item) = pending.pop() {
            match item {
                Array(nodes, prefix) => self.items(nodes, &prefix, &mut pending),
                One(node, place) => {
                    let addr = key(node);
                    if targets.contains(&addr) {
                        found.entry(addr).or_insert_with(|| place.clone());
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
                            .or_insert_with(|| (place.clone(), node));
                    }
                    if let Some(children) = node.children() {
                        pending.push(Array(children, place.at("/children")));
                    }
                    secondary_node_paths(node, &place, &mut pending);
                }
            }
        }
        found
            .into_iter()
            .filter_map(|(addr, place)| self.resolve(place).map(|located| (addr, located)))
            .collect()
    }

    fn items(
        &self,
        nodes: &'n [ast::Node<'a>],
        prefix: &Place,
        pending: &mut Vec<PathItem<'n, 'a>>,
    ) {
        let origins = (!nodes.is_empty())
            .then(|| self.origins(crate::snippet::origin::key(nodes)))
            .flatten();
        for (i, node) in nodes.iter().enumerate().rev() {
            let origin = origins
                .and_then(|o| o.get(i).copied())
                .unwrap_or(Origin::Authored(i));
            pending.push(PathItem::One(node, self.place(prefix, origin)));
        }
    }

    /// The origins of the list at address `list`, from the include flattening or the expansion.
    fn origins(&self, list: usize) -> Option<&'k [Origin]> {
        self.flat
            .and_then(|flat| flat.at(list))
            .or_else(|| self.kept.and_then(|kept| kept.at(list)))
    }

    /// The place of an item of a list at `prefix` that came from `origin`.
    fn place(&self, prefix: &Place, origin: Origin) -> Place {
        match origin {
            Origin::Authored(j) => prefix.at(&format!("/{j}")),
            Origin::Used { index, site } => {
                let mut place = prefix.at(&format!("/{index}"));
                place.used = Some(site);
                place
            }
            Origin::Copied { def, k } => Place::new(def, format!("/children/{k}")),
            Origin::Included { from, at, list, k } => {
                let origin_of = |list: usize, i: usize| {
                    self.origins(list)
                        .and_then(|o| o.get(i).copied())
                        .unwrap_or(Origin::Authored(i))
                };
                let include = self.place(prefix, origin_of(from, at)).at("/children");
                self.place(&include, origin_of(list, k))
            }
        }
    }

    /// The place of `place` from the document; none for a definition the walk did not meet.
    fn resolve(&self, place: Place) -> Option<Located<'n, 'a>> {
        if place.anchor == 0 {
            let stand_in = place.used.map_or(StandIn::Itself, |site| StandIn::Use {
                pos: site.pos,
                file: site
                    .file
                    .and_then(|at| self.kept.and_then(|kept| kept.file(at)))
                    .map(str::to_string),
            });
            return Some(Located {
                path: place.path,
                stand_in,
            });
        }
        let (at, definition) = self.definitions.get(&place.anchor)?;
        let stand_in = descendant(definition, &place.path).map_or(StandIn::Itself, StandIn::Node);
        Some(Located {
            path: format!("{}{}", at.path, place.path),
            stand_in,
        })
    }
}

/// The node at `path` below `root`, a definition the expansion left as authored.
fn descendant<'n, 'a>(root: &'n ast::Node<'a>, path: &str) -> Option<&'n ast::Node<'a>> {
    use PathItem::{Array, One};
    let mut pending = vec![One(root, Place::new(0, String::new()))];
    while let Some(item) = pending.pop() {
        match item {
            Array(nodes, prefix) => {
                for (i, node) in nodes.iter().enumerate() {
                    pending.push(One(node, prefix.at(&format!("/{i}"))));
                }
            }
            One(node, place) if place.path == path => return Some(node),
            One(node, place) => {
                if !path.starts_with(&format!("{}/", place.path)) {
                    continue;
                }
                if let Some(children) = node.children() {
                    pending.push(Array(children, place.at("/children")));
                }
                secondary_node_paths(node, &place, &mut pending);
            }
        }
    }
    None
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
        .chain(losses.carriers.iter().filter_map(|loss| loss.site))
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
    for loss in &mut losses.destinations {
        let Some((located, field)) = loss
            .site
            .as_ref()
            .and_then(|(addr, field)| found.get(addr).map(|l| (l, field)))
        else {
            continue;
        };
        loss.path = Some(format!("{}{field}", located.path));
        match located.stand_in {
            StandIn::Itself => {}
            StandIn::Use { pos, ref file } => {
                loss.pos = pos;
                loss.file.clone_from(file);
            }
            StandIn::Node(node) => {
                loss.pos = node.pos().copied();
                loss.file = file_of(node);
            }
        }
    }
    for loss in &mut losses.carriers {
        let Some(located) = loss.site.and_then(|addr| found.get(&addr)) else {
            continue;
        };
        loss.path = Some(located.path.clone());
        match located.stand_in {
            StandIn::Itself => {}
            StandIn::Use { pos, ref file } => {
                loss.pos = pos;
                loss.regions.clear();
                loss.file.clone_from(file);
            }
            StandIn::Node(node) => {
                loss.pos = node.pos().copied();
                loss.regions = crate::html::carrier_attribute_regions(node);
                loss.file = file_of(node);
            }
        }
    }
}
