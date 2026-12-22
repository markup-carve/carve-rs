//! The one walk over the lint tree. The range index, the node rules and the control comments read
//! their nodes from it instead of walking the tree each.
//!
//! The walk keeps the stack order the range, node-rule and control walks used (a node, then its
//! children last first), so their records keep their order.

mod wiki;

use super::nodes::{self, ScopedItem as Item};
use super::{Holder, LazyPath, Range};
use crate::Arena;
use crate::view::V;
use std::cell::OnceCell;

#[derive(Clone, Copy)]
pub(super) enum Segment<'a> {
    Key(&'a str),
    Index(usize),
}

pub(super) struct PathNode<'a> {
    pub(super) segment: Segment<'a>,
    pub(super) len: usize,
    pub(super) previous: Option<&'a PathNode<'a>>,
}

impl<'a> PathNode<'a> {
    fn child(arena: &'a Arena, parent: Option<&'a Self>, segment: Segment<'a>) -> &'a Self {
        let width = match segment {
            Segment::Key(key) => key.len(),
            Segment::Index(index) => index
                .checked_ilog10()
                .map_or(1, |digits| digits as usize + 1),
        };
        arena.alloc(Self {
            len: parent.map_or(0, |node| node.len) + 1 + width,
            segment,
            previous: parent,
        })
    }
}

/// The JSON pointer of a path, `""` for the root.
pub(super) fn path_text(path: Option<&PathNode<'_>>) -> String {
    use std::fmt::Write as _;
    let mut segments = Vec::new();
    let mut current = path;
    while let Some(node) = current {
        segments.push(node.segment);
        current = node.previous;
    }
    let mut text = String::with_capacity(path.map_or(0, |node| node.len));
    for segment in segments.into_iter().rev() {
        text.push('/');
        match segment {
            Segment::Key(key) => text.push_str(key),
            Segment::Index(index) => {
                let _ = write!(text, "{index}");
            }
        }
    }
    text
}

pub(super) struct Walk<'t, 'a> {
    pub(super) ranges: Vec<Range<'a>>,
    pub(super) items: Vec<Item<'t, 'a>>,
    /// The line comments, the candidates for lint controls.
    pub(super) comments: Vec<V<'t>>,
    /// The nodes that hold `children`, which the ranges point into.
    pub(super) holders: Vec<Holder>,
    /// The node of each range, for the `node` field of the data rules.
    pub(super) values: Vec<V<'t>>,
}

/// What the node rules carry down; `None` below `data`, `props`, `pos` and `segments`.
#[derive(Clone, Copy)]
struct Rules<'a> {
    parents: Option<&'a nodes::Parent<'a>>,
}

struct Entry<'t, 'a> {
    value: V<'t>,
    path: Option<&'a PathNode<'a>>,
    rules: Option<Rules<'a>>,
    place: Place,
}

/// Where a value sits for the data rules: its holder, its index in a `children` list and that list.
#[derive(Clone, Copy, Default)]
struct Place {
    holder: Option<u32>,
    index: Option<u32>,
    /// The `children` list this value is an item of, as an index into `Visit::lists`.
    list: Option<usize>,
    /// The value is a `children` list.
    children: bool,
}

#[derive(Clone, Copy)]
enum Mode {
    Full,
    Writer,
}

struct Visit<'t, 'a, 's> {
    arena: &'a Arena,
    source: &'s str,
    labels: Option<wiki::Labels<'t>>,
    walk: Walk<'t, 'a>,
    pending: Vec<Entry<'t, 'a>>,
    /// Per `children` list: the item index and range of the item recorded last. Items are met last
    /// to first.
    lists: Vec<Option<(u32, u32)>>,
}

impl<'t: 'a, 'a> Walk<'t, 'a> {
    pub(super) const fn empty() -> Self {
        Self {
            ranges: Vec::new(),
            items: Vec::new(),
            comments: Vec::new(),
            holders: Vec::new(),
            values: Vec::new(),
        }
    }

    pub(super) fn claimed(
        tree: V<'t>,
        arena: &'t Arena,
        source: &str,
        core: &'t crate::ast::Document<'t>,
    ) -> Self {
        let labels = (source.contains(":wiki[") || source.contains(":cite["))
            .then(|| wiki::Labels::of(core, arena, source));
        Self::run(tree, arena, source, Mode::Full, labels)
    }

    /// Every record of `tree`.
    pub(super) fn new(tree: V<'t>, arena: &'a Arena, source: &str) -> Self {
        Self::run(tree, arena, source, Mode::Full, None)
    }

    /// Keep the group tree cached, but release all scratch paths after one walk.
    pub(super) fn for_writer(tree: V<'t>, arena: &'a Arena, source: &str) -> Self {
        Self::run(tree, arena, source, Mode::Writer, None)
    }

    fn run(
        tree: V<'t>,
        arena: &'a Arena,
        source: &str,
        mode: Mode,
        labels: Option<wiki::Labels<'t>>,
    ) -> Self {
        let mut visit = Visit {
            arena,
            source,
            labels,
            walk: Self::empty(),
            pending: vec![Entry {
                value: tree,
                path: None,
                rules: (!matches!(mode, Mode::Writer)).then_some(Rules { parents: None }),
                place: Place::default(),
            }],
            lists: Vec::new(),
        };
        while let Some(entry) = visit.pending.pop() {
            if let Some(items) = entry.value.as_array() {
                visit.array(&entry, items);
            } else if entry.value.is_object() {
                visit.object(&entry);
            }
        }
        visit.walk
    }
}

impl<'t: 'a, 'a> Visit<'t, 'a, '_> {
    fn display_runs(&self, entry: &Entry<'t, 'a>) -> Option<&[&'t crate::ast::Node<'t>]> {
        let labels = self.labels.as_ref()?;
        let holder = self.walk.holders.get(entry.place.holder? as usize)?;
        let V::Node(crate::ast::Node::InlineExtension(ext)) =
            self.walk.values.get(holder.range? as usize)?
        else {
            return None;
        };
        if !matches!(ext.name, "carve.wiki" | "carve.cite")
            || !matches!(entry.path?.segment, Segment::Key("fallback"))
        {
            return None;
        }
        labels.get(ext.pos?.start_offset)
    }

    fn array(&mut self, entry: &Entry<'t, 'a>, items: crate::view::Arr<'t>) {
        if let Some(runs) = self.display_runs(entry) {
            let path = Some(PathNode::child(self.arena, entry.path, Segment::Index(0)));
            let published: Vec<_> = runs
                .iter()
                .enumerate()
                .map(|(index, node)| Entry {
                    value: V::Node(node),
                    path,
                    rules: entry.rules,
                    place: Place {
                        index: u32::try_from(index).ok(),
                        ..entry.place
                    },
                })
                .collect();
            self.pending.extend(published);
            return;
        }
        let list = entry.place.children.then(|| {
            self.lists.push(None);
            self.lists.len() - 1
        });
        for (index, item) in items.iter().enumerate() {
            if item.is_container() {
                let place = Place {
                    holder: entry.place.holder,
                    index: u32::try_from(index).ok(),
                    list,
                    children: entry.place.children,
                };
                self.push(item, entry.path, Segment::Index(index), entry.rules, place);
            }
        }
    }

    fn push(
        &mut self,
        value: V<'t>,
        parent: Option<&'a PathNode<'a>>,
        segment: Segment<'a>,
        rules: Option<Rules<'a>>,
        place: Place,
    ) {
        if !value.may_hold_nodes() {
            return;
        }
        self.pending.push(Entry {
            value,
            path: Some(PathNode::child(self.arena, parent, segment)),
            rules,
            place,
        });
    }

    fn object(&mut self, entry: &Entry<'t, 'a>) {
        let value = entry.value;
        let kind = value.ty().as_str();
        let own = self.record(entry, kind);
        let parents = entry.rules.map(|rules| self.item(entry, kind, rules));
        // A text leaf has its range and rules now. Neither its attributes
        // nor its position can contain a descendant node.
        if kind == Some("text") {
            return;
        }
        value.each(&mut |key, child| {
            if !child.is_container() {
                return;
            }
            let rules = entry
                .rules
                .zip(parents)
                .and_then(|(_, parents)| Self::child_rules(key, parents));
            let place = self.child_place(entry, key, own, child.is_array());
            self.push(child, entry.path, Segment::Key(key), rules, place);
        });
    }

    /// The place of a child under `key`. A path's holder is the node before its last `/children/` or
    /// `/title/`; the document's children have none.
    fn child_place(
        &mut self,
        entry: &Entry<'t, 'a>,
        key: &str,
        own: Option<u32>,
        list: bool,
    ) -> Place {
        if matches!(entry.value, V::Slots(_)) && matches!(key, "caption" | "title") {
            return self.title_place(entry.place.holder);
        }
        let title = key == "title" && list && own.is_some();
        let claimed = matches!(key, "slots" | "fallback")
            && matches!(
                entry.value,
                V::Node(crate::ast::Node::BlockExtension(_) | crate::ast::Node::InlineExtension(_))
            );
        if key != "children" && !title && !claimed {
            return Place {
                holder: entry.place.holder,
                ..Place::default()
            };
        }
        let holder = if entry.path.is_some() {
            self.walk.holders.push(Holder {
                range: own,
                up: entry.place.holder,
                index: entry.place.index,
                title,
            });
            u32::try_from(self.walk.holders.len() - 1).ok()
        } else {
            None
        };
        Place {
            holder,
            index: None,
            list: None,
            children: true,
        }
    }

    /// The slots map has no range. Use its positioned extension as the
    /// inline leaf without changing the holder of sibling block slots.
    fn title_place(&mut self, holder: Option<u32>) -> Place {
        let Some(parent) = holder.and_then(|i| self.walk.holders.get(i as usize)) else {
            return Place::default();
        };
        let index = u32::try_from(self.walk.holders.len()).ok();
        self.walk.holders.push(Holder {
            title: true,
            ..*parent
        });
        Place {
            holder: index,
            children: true,
            ..Place::default()
        }
    }

    /// A synthetic title in a fallback has no public position. Its
    /// paragraph still owns the positioned inlines it wraps.
    fn position(value: V<'t>) -> Option<crate::ast::Pos> {
        use crate::ast::{Node, Pos};
        if let Some(pos) = value.pos() {
            if let V::Pos(pos) = pos {
                return Some(*pos);
            }
            let number = |key| u32::try_from(pos.at(key).as_u64()?).ok();
            return Some(Pos {
                start_offset: number("startOffset")?,
                end_offset: number("endOffset")?,
                start_line: number("startLine")?,
                end_line: number("endLine")?,
                ..Pos::default()
            });
        }
        let V::Node(node @ (Node::Paragraph(_) | Node::Strong(_))) = value else {
            return None;
        };
        let mut children = node.children()?;
        while let [Node::Strong(strong)] = children {
            children = strong.children;
        }
        let first = children.first()?.pos()?;
        let last = children.last()?.pos()?;
        Some(Pos {
            end_line: last.end_line,
            end_column: last.end_column,
            end_offset: last.end_offset,
            ..*first
        })
    }

    /// The range of a positioned node and the line comment candidates; the new range's index.
    fn record(&mut self, entry: &Entry<'t, 'a>, kind: Option<&'a str>) -> Option<u32> {
        let value = entry.value;
        // The layout of a claimed div still owns a colon fence and its body.
        let kind = match value {
            V::Node(crate::ast::Node::BlockExtension(ext))
                if ext
                    .source
                    .is_some_and(|s| s.form == crate::ast::ExtensionForm::Div) =>
            {
                crate::ast::ExtensionForm::Div.as_str()
            }
            _ => kind?,
        };
        let mut own = None;
        if let Some(pos) = Self::position(value) {
            let number = |key| pos_number(&pos, key);
            own = u32::try_from(self.walk.ranges.len()).ok();
            self.walk.ranges.push(Range {
                start: number("startOffset"),
                end: number("endOffset"),
                path: LazyPath {
                    node: entry.path,
                    text: OnceCell::new(),
                },
                kind,
                start_line: number("startLine"),
                end_line: number("endLine"),
                has_attrs: value.get("attrs").is_some(),
                lifted_attrs: value.get("lang").is_some() || value.get("dir").is_some(),
                footnote_key: (kind == "footnote_ref")
                    .then(|| value.at("key").as_str())
                    .flatten(),
                form_block: value.at("form") == "block",
                image_line: kind == "paragraph"
                    && value
                        .at("children")
                        .as_array()
                        .and_then(crate::view::Arr::single)
                        .is_some_and(|child| child.ty().as_str() == Some("image")),
                holder: entry.place.holder,
                index: entry.place.index.unwrap_or(0),
                prev: None,
                joined: false,
                synthetic: matches!(value, V::Node(crate::ast::Node::Paragraph(p)) if p.pos.is_none()),
            });
            self.walk.values.push(value);
            if let (Some(slot), Some(at), Some(made)) = (
                entry.place.list.and_then(|list| self.lists.get_mut(list)),
                entry.place.index,
                own,
            ) {
                super::link_prev(slot, at, made, &mut self.walk.ranges);
            }
        }
        if kind == "comment" && value.at("form") == "line" {
            self.walk.comments.push(value);
        }
        own
    }

    /// Records a typed node for the node rules; the parent chain its children carry.
    fn item(
        &mut self,
        entry: &Entry<'t, 'a>,
        kind: Option<&'a str>,
        rules: Rules<'a>,
    ) -> Option<&'a nodes::Parent<'a>> {
        let Some(kind) = kind else {
            return rules.parents;
        };
        let bounds = entry.value.offsets();
        let raw = bounds
            .and_then(|(start, end)| self.source.get(start..end))
            .unwrap_or("");
        if nodes::needs_hand_node(kind, raw) {
            self.walk.items.push(Item {
                node: entry.value,
                bounds,
                path: OnceCell::new(),
                path_node: entry.path,
                parents: rules.parents,
            });
        }
        if kind == "text" {
            return rules.parents;
        }
        Some(
            &*self.arena.alloc(nodes::Parent {
                kind,
                key: (kind == "footnote")
                    .then(|| entry.value.at("key").as_str())
                    .flatten(),
                depth: rules.parents.map_or(0, |parent| parent.depth + 1),
                previous: rules.parents,
            }),
        )
    }

    fn child_rules(key: &str, parents: Option<&'a nodes::Parent<'a>>) -> Option<Rules<'a>> {
        if matches!(key, "data" | "props" | "pos" | "segments") {
            return None;
        }
        Some(Rules { parents })
    }
}

fn pos_number(pos: &crate::ast::Pos, key: &str) -> usize {
    usize::try_from(match key {
        "startOffset" => pos.start_offset,
        "endOffset" => pos.end_offset,
        "startLine" => pos.start_line,
        _ => pos.end_line,
    })
    .unwrap_or(0)
}
