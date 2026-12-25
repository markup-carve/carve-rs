//! Where the nodes of a tree stand: the pointer, the file and the place in the export (C2-A-173).

use super::Target;
use super::common::{sv, ty};
use super::list_table::list_table_rows;
use super::order::{Kind, Order};
use crate::api::{ByteRange, IncludedBy};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// The pointer of a node, the file an include around it read and the include chain (C2-N-087).
pub(super) struct Place {
    pub path: String,
    pub file: Option<String>,
    pub chain: Vec<IncludedBy>,
    pub order: Order,
}

/// The byte range of a node.
pub(super) fn range_of(node: &Value) -> Option<ByteRange> {
    let pos = node.get("pos")?;
    Some(ByteRange {
        start_offset: usize::try_from(pos.get("startOffset")?.as_u64()?).ok()?,
        end_offset: usize::try_from(pos.get("endOffset")?.as_u64()?).ok()?,
    })
}

/// A node as a key. The borrow keeps the node alive as long as the map, so no other node can take its address
/// (carve-rs#6300): a raw address must not key a map.
#[derive(Clone, Copy)]
pub(super) struct NodeId<'v>(&'v Value);

impl<'v> NodeId<'v> {
    pub fn of(node: &'v Value) -> Self {
        Self(node)
    }

    pub fn node(self) -> &'v Value {
        self.0
    }
}

impl PartialEq for NodeId<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for NodeId<'_> {}

impl Hash for NodeId<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::from_ref(self.0).hash(state);
    }
}

pub(super) fn locations<'v>(
    document: &'v Value,
    targets: &[NodeId<'v>],
    origins: &super::profile::Origins,
    target: Target,
) -> HashMap<NodeId<'v>, Place> {
    let wanted: HashSet<_> = targets.iter().copied().collect();
    let mut found = HashMap::new();
    locate(
        document,
        &mut String::new(),
        &mut Around::default(),
        &mut Seek {
            wanted: &wanted,
            origins,
            found: &mut found,
            target,
            kinds: Vec::new(),
        },
    );
    found
}

/// The files the include nodes around a node read, and their sites, innermost last.
#[derive(Default)]
pub(super) struct Around {
    pub files: Vec<String>,
    pub chain: Vec<IncludedBy>,
}

impl Around {
    /// The range and file of an expanded include, whose children another file gives.
    pub fn include_site(include: &Value) -> Option<(Option<ByteRange>, String)> {
        if ty(include) != "include" || include.get("children").is_none() {
            return None;
        }
        let file = sv(include, "file")?.to_string();
        let range = range_of(include);
        Some((range, file))
    }

    /// Enters the children of an include that read `file`; `true` when its site was known.
    fn enter(&mut self, include: &Value, file: &str) -> bool {
        let range = Self::include_site(include).and_then(|(range, _)| range);
        self.enter_site(range, file)
    }

    pub fn enter_site(&mut self, range: Option<ByteRange>, file: &str) -> bool {
        let site = range.map(|range| IncludedBy {
            file: self.files.last().cloned(),
            range,
        });
        let sited = site.is_some();
        self.chain.extend(site);
        self.files.push(file.to_string());
        sited
    }

    pub fn leave(&mut self, sited: bool) {
        self.files.pop();
        if sited {
            self.chain.pop();
        }
    }
}

struct Seek<'a, 'v> {
    wanted: &'a HashSet<NodeId<'v>>,
    origins: &'a super::profile::Origins,
    found: &'a mut HashMap<NodeId<'v>, Place>,
    target: Target,
    /// What the node being read and those around it are.
    kinds: Vec<Kind>,
}

impl<'v> Seek<'_, 'v> {
    /// Places the node where the walk stands.
    fn place(&mut self, at: NodeId<'v>, pointer: &str, around: &Around) {
        let (target, kinds) = (self.target, &self.kinds);
        self.found.entry(at).or_insert_with(|| Place {
            path: pointer.to_string(),
            file: around.files.last().cloned(),
            chain: around.chain.clone(),
            order: Order::read(target, kinds, pointer),
        });
    }
}

fn locate<'v>(node: &'v Value, pointer: &mut String, around: &mut Around, seek: &mut Seek<'_, 'v>) {
    if seek.found.len() == seek.wanted.len() {
        return;
    }
    let id = NodeId::of(node);
    let is_node = node.is_object();
    if is_node {
        seek.kinds
            .push(Kind::of(ty(node)).at(seek.target, || list_table_rows(node).is_some()));
    }
    if seek.wanted.contains(&id) {
        seek.place(id, pointer, around);
    }
    locate_below(node, pointer, around, seek);
    if is_node {
        seek.kinds.pop();
    }
}

fn locate_below<'v>(
    node: &'v Value,
    pointer: &mut String,
    around: &mut Around,
    seek: &mut Seek<'_, 'v>,
) {
    let Some(map) = node.as_object() else {
        if let Some(items) = node.as_array() {
            let origin = seek.origins.get(&std::ptr::from_ref(items));
            for (at, item) in items.iter().enumerate() {
                let index = origin.and_then(|o| o.get(at)).copied().unwrap_or(at);
                let len = pointer.len();
                pointer.push('/');
                pointer.push_str(&index.to_string());
                locate(item, pointer, around, seek);
                pointer.truncate(len);
            }
        }
        return;
    };
    let read = (ty(node) == "include" && node.get("children").is_some())
        .then(|| sv(node, "file"))
        .flatten();
    for (key, value) in map {
        if key == "pos" || key == "attrs" || !(value.is_object() || value.is_array()) {
            continue;
        }
        let len = pointer.len();
        pointer.push('/');
        pointer.push_str(key);
        match read.filter(|_| key == "children") {
            Some(file) => {
                let sited = around.enter(node, file);
                locate(value, pointer, around, seek);
                around.leave(sited);
            }
            None => locate(value, pointer, around, seek),
        }
        pointer.truncate(len);
    }
}
