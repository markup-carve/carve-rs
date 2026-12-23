//! Where the nodes of a tree stand: the pointer, the file and the place in the export (C2-A-173).

use super::Target;
use super::common::{sv, ty};
use super::list_table::is_list_table_div;
use super::order::{Kind, Order};
use crate::api::{ByteRange, IncludedBy};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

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

/// The address of a node.
pub(super) type At = *const Value;

/// What a place is looked up for: a node of the tree, or the loss of this index on a copy of a node, whose address
/// a later copy can have again.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Sought {
    Node(At),
    Copy(usize),
}

/// The losses on copies of the nodes below a node of the tree, with their type, by offsets: a list table is written from
/// such copies.
pub(super) type Copies = HashMap<At, Copied>;
pub(super) type Copied = HashMap<(usize, usize), Vec<(String, usize)>>;

pub(super) fn locations(
    document: &Value,
    targets: &[At],
    copies: &Copies,
    origins: &super::profile::Origins,
    target: Target,
) -> HashMap<Sought, Place> {
    let wanted: HashSet<_> = targets.iter().copied().collect();
    let mut found = HashMap::new();
    let copied = copies.values().flat_map(HashMap::values);
    locate(
        document,
        &mut String::new(),
        &mut Around::default(),
        &mut Seek {
            wanted: &wanted,
            count: wanted.len() + copied.map(Vec::len).sum::<usize>(),
            copies,
            copied: None,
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

struct Seek<'a> {
    wanted: &'a HashSet<At>,
    /// How many places there are to find.
    count: usize,
    copies: &'a Copies,
    /// The copies made of nodes below the node being read.
    copied: Option<&'a Copied>,
    origins: &'a super::profile::Origins,
    found: &'a mut HashMap<Sought, Place>,
    target: Target,
    /// What the node being read and those around it are.
    kinds: Vec<Kind>,
}

impl Seek<'_> {
    /// Places the node, or a copy of it, where the walk stands.
    fn place(&mut self, at: Sought, pointer: &str, around: &Around) {
        let (target, kinds) = (self.target, &self.kinds);
        self.found.entry(at).or_insert_with(|| Place {
            path: pointer.to_string(),
            file: around.files.last().cloned(),
            chain: around.chain.clone(),
            order: Order::read(target, kinds, pointer),
        });
    }

    fn place_copies(&mut self, node: &Value, pointer: &str, around: &Around) {
        let copies = self
            .copied
            .zip(range_of(node))
            .and_then(|(copied, range)| copied.get(&(range.start_offset, range.end_offset)));
        for (kind, at) in copies.into_iter().flatten() {
            if kind == ty(node) {
                self.place(Sought::Copy(*at), pointer, around);
            }
        }
    }
}

fn locate(node: &Value, pointer: &mut String, around: &mut Around, seek: &mut Seek<'_>) {
    if seek.found.len() == seek.count {
        return;
    }
    let address = std::ptr::from_ref(node);
    let is_node = node.is_object();
    if is_node {
        seek.kinds
            .push(Kind::of(ty(node)).at(seek.target, || is_list_table_div(node)));
    }
    if seek.wanted.contains(&address) {
        seek.place(Sought::Node(address), pointer, around);
    }
    seek.place_copies(node, pointer, around);
    let outer = seek.copied;
    let copied = matches!(ty(node), "div" | "block_extension")
        .then(|| seek.copies.get(&address))
        .flatten();
    seek.copied = copied.or(outer);
    locate_below(node, copied.is_some(), pointer, around, seek);
    seek.copied = outer;
    if is_node {
        seek.kinds.pop();
    }
}

fn locate_below(
    node: &Value,
    is_copied: bool,
    pointer: &mut String,
    around: &mut Around,
    seek: &mut Seek<'_>,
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
        // The copies are made of the slots or the children.
        if is_copied && key == "fallback" {
            continue;
        }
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
