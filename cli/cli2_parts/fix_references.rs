//! The references of a document that a fix pass must keep: what each one resolves to, and which text is its label.
use super::fix_map::EditMap;
use crate::ast::owned::{Children, Document, Node, Pos};
use crate::ast::{ImageRefForm, LinkRefForm, XrefNamespace};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

pub(super) type Region = Range<usize>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Link,
    Autolink,
    /// A link, an autolink or a cross-reference inside a link, which is written as its text.
    NestedLink,
    Image,
    Footnote,
    Abbreviation,
    Xref,
}

/// The label a reference shares with its definition and with other references, or the id it names.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Group {
    Link(String),
    Footnote(String),
    Abbreviation(String),
    Id(String),
}

/// A byte offset of the source, or of an included file, which no fix moves.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Place {
    Own(usize),
    Included(String, usize),
}

impl Place {
    fn own(&self) -> Option<usize> {
        match self {
            Self::Own(offset) => Some(*offset),
            Self::Included(..) => None,
        }
    }
}

/// A resolved link, image, footnote reference, abbreviation or cross-reference.
struct Use {
    kind: Kind,
    group: Group,
    at: Place,
    /// `None` in an included file, and where it names an id: no fix changes a label there.
    label: Option<Region>,
    /// `None` in an included file.
    whole: Option<Region>,
    /// Where the definition or the heading starts that it resolves to.
    target: Option<Place>,
    /// The target of the link around a nested one.
    outer: Option<Place>,
}

pub(super) struct References {
    /// In source order; those of included files stand last.
    uses: Vec<Use>,
    /// The range of each definition label or heading that a use resolves to.
    targets: HashMap<Group, Region>,
    /// The ranges of all definition labels and headings.
    anchors: Vec<Region>,
}

/// A definition or a heading, with its label where it stands in the source itself.
#[derive(Clone)]
struct Target {
    place: Place,
    label: Option<Region>,
}

struct Reader<'s> {
    source: &'s str,
    headings: HashMap<String, Target>,
    /// The first definition of each group in each file, the source being `None`.
    definitions: HashMap<(Option<String>, Group), Target>,
    /// The nodes in the last link that stands in no other one, and its target.
    linked: (HashSet<*const Node>, Option<Place>),
    references: References,
}

impl References {
    pub(super) fn read(document: &Document, source: &str) -> Self {
        let mut reader = Reader {
            source,
            headings: HashMap::new(),
            definitions: HashMap::new(),
            linked: (HashSet::new(), None),
            references: Self {
                uses: Vec::new(),
                targets: HashMap::new(),
                anchors: Vec::new(),
            },
        };
        for node in &document.children {
            visit(node, &mut |node| reader.read_anchor(node));
        }
        for node in &document.children {
            visit(node, &mut |node| reader.read_use(node));
        }
        let mut references = reader.references;
        references
            .uses
            .sort_by_key(|found| found.at.own().unwrap_or(usize::MAX));
        references
    }

    pub(super) fn is_empty(&self) -> bool {
        self.uses.is_empty()
    }
}

pub(super) fn visit(node: &Node, found: &mut dyn FnMut(&Node)) {
    found(node);
    node.for_each_child(&mut |child| visit(child, found));
    let slots = match node {
        Node::BlockExtension(extension) => extension.slots.as_ref(),
        Node::InlineExtension(extension) => extension.slots.as_ref(),
        _ => None,
    };
    for child in slots
        .into_iter()
        .flat_map(|slots| slots.0.iter().flat_map(|slot| slot.nodes.iter()))
    {
        visit(child, found);
    }
}

pub(super) fn region(pos: Option<&Pos>) -> Option<Region> {
    let pos = pos.filter(|pos| pos.file.is_none())?;
    Some(pos.start()..pos.end())
}

/// A definition up to its content, which is no part of the label.
fn label_before(whole: Option<Region>, content: &Children) -> Option<Region> {
    let whole = whole?;
    let end = region(content.iter().next().and_then(Node::pos)).map_or(whole.end, |own| own.start);
    Some(whole.start..end)
}

fn fragment(href: &str) -> Option<String> {
    let id = href.strip_prefix('#')?;
    Some(crate::lint::decoded_fragment(id).unwrap_or_else(|| id.to_string()))
}

fn place(pos: &Pos) -> Place {
    match &pos.file {
        Some(file) => Place::Included(file.to_string(), pos.start()),
        None => Place::Own(pos.start()),
    }
}

fn file(node: &Node) -> Option<String> {
    node.pos()?.file.as_ref().map(ToString::to_string)
}

impl Reader<'_> {
    fn read_anchor(&mut self, node: &Node) {
        let Some(pos) = node.pos() else { return };
        let whole = region(Some(pos));
        let (group, label) = match node {
            Node::Heading(heading) => {
                let id = heading.attrs.as_ref().and_then(|attrs| attrs.id.clone());
                let id = id.or_else(|| heading.generated_id.as_ref().map(ToString::to_string));
                self.references.anchors.extend(whole.clone());
                if let Some(id) = id {
                    self.headings.entry(id).or_insert_with(|| Target {
                        place: place(pos),
                        label: whole,
                    });
                }
                return;
            }
            Node::LinkReferenceDefinition(definition) => {
                (Group::Link(definition.key.to_string()), whole)
            }
            Node::AbbreviationDef(definition) => {
                (Group::Abbreviation(definition.key.to_string()), whole)
            }
            Node::Footnote(note) => (
                Group::Footnote(note.key.to_string()),
                label_before(whole, &note.children),
            ),
            _ => return,
        };
        self.references.anchors.extend(label.clone());
        let target = Target {
            place: place(pos),
            label,
        };
        self.definitions
            .entry((file(node), group))
            .or_insert(target);
    }

    /// C2-N-054: a definition is looked up in the file of the use, then outward. One in a file between it and the source
    /// is left out, as no fix changes either.
    fn definition(&self, node: &Node, group: &Group) -> Option<Target> {
        let in_file = |file| self.definitions.get(&(file, group.clone()));
        in_file(file(node)).or_else(|| in_file(None)).cloned()
    }

    fn is_nested(&self, node: &Node) -> bool {
        self.linked.0.contains(&std::ptr::from_ref(node))
    }

    fn read_use(&mut self, node: &Node) {
        let labeled = |key: Option<&str>| Group::Link(key.unwrap_or_default().to_string());
        match node {
            Node::Link(link) => {
                let Some(href) = &link.href else { return };
                let kind = Kind::Link;
                let group = labeled(link.key.as_deref());
                let heading = fragment(href).filter(|id| self.headings.contains_key(id));
                match link.ref_form {
                    Some(form) => {
                        self.add_labeled(kind, node, group, form == LinkRefForm::Full, href);
                    }
                    None if heading.is_some() => self.add_named(kind, node, heading),
                    None => self.add(kind, node, group, None, None),
                }
                if !self.is_nested(node) {
                    let mut inside = HashSet::new();
                    visit(node, &mut |child| {
                        inside.insert(std::ptr::from_ref(child));
                    });
                    let target = self
                        .references
                        .uses
                        .last()
                        .and_then(|own| own.target.clone());
                    self.linked = (inside, target);
                }
            }
            Node::Autolink(_) => self.add(Kind::Autolink, node, labeled(None), None, None),
            Node::Image(image) => {
                if let (Some(src), Some(form)) = (&image.src, image.ref_form) {
                    let group = labeled(image.key.as_deref());
                    self.add_labeled(Kind::Image, node, group, form == ImageRefForm::Full, src);
                }
            }
            Node::FootnoteRef(note) => {
                let group = Group::Footnote(note.key.to_string());
                let definition = self.definition(node, &group);
                if definition.is_some() {
                    self.add(Kind::Footnote, node, group, region(node.pos()), definition);
                }
            }
            Node::Abbreviation(term) => {
                let group = Group::Abbreviation(term.key.to_string());
                let definition = self.definition(node, &group);
                self.add(
                    Kind::Abbreviation,
                    node,
                    group,
                    region(node.pos()),
                    definition,
                );
            }
            Node::Xref(xref) if xref.namespace == XrefNamespace::Heading => {
                self.add_named(Kind::Xref, node, Some(xref.key.to_string()));
            }
            _ => {}
        }
    }

    /// The text of a full reference is no part of its label.
    fn use_label(&self, whole: Region, full: bool) -> Region {
        let text = self.source.get(whole.clone()).filter(|_| full);
        let start = text
            .and_then(|text| text.rfind("]["))
            .map_or(whole.start, |at| whole.start + at + 1);
        start..whole.end
    }

    fn add_labeled(
        &mut self,
        kind: Kind,
        node: &Node,
        group: Group,
        full: bool,
        destination: &str,
    ) {
        let heading = || self.headings.get(&fragment(destination)?).cloned();
        let target = self.definition(node, &group).or_else(heading);
        let label = region(node.pos()).map(|whole| self.use_label(whole, full));
        self.add(kind, node, group, label, target);
    }

    /// A cross-reference, or a link without a label, to the id of a heading.
    fn add_named(&mut self, kind: Kind, node: &Node, id: Option<String>) {
        let Some(id) = id else { return };
        if let Some(heading) = self.headings.get(&id).cloned() {
            self.add(kind, node, Group::Id(id), None, Some(heading));
        }
    }

    fn add(
        &mut self,
        kind: Kind,
        node: &Node,
        group: Group,
        label: Option<Region>,
        target: Option<Target>,
    ) {
        let Some(pos) = node.pos() else { return };
        if let Some(range) = target.as_ref().and_then(|target| target.label.clone()) {
            let targets = &mut self.references.targets;
            targets.entry(group.clone()).or_insert(range);
        }
        let nestable = matches!(kind, Kind::Link | Kind::Autolink | Kind::Xref);
        let nested = nestable && self.is_nested(node);
        self.references.uses.push(Use {
            kind: if nested { Kind::NestedLink } else { kind },
            group,
            at: place(pos),
            label,
            whole: region(Some(pos)),
            target: target.map(|target| target.place),
            outer: self.linked.1.clone().filter(|_| nested),
        });
    }
}

/// A reference that the fixes broke or moved to another target.
pub(super) struct LostUse {
    group: Group,
    /// Its place in the fixed source, or in the source where the fixes replaced the text around it. `None` in an
    /// included file.
    pub(super) at: Option<usize>,
    /// The definition label or heading of the source that has taken the reference over, or that makes a link of the text
    /// around it.
    taker: Option<Region>,
    /// A link now stands around it.
    in_link: bool,
    /// Its label in the source, or all of one without a label. An edit beside it can end it, as in `HTML~~x~~`.
    label: Option<Region>,
}

impl LostUse {
    fn new(own: &Use, at: Option<usize>, taker: Option<Region>, in_link: bool) -> Self {
        Self {
            group: own.group.clone(),
            at,
            taker,
            in_link,
            label: own.label.clone().or_else(|| own.whole.clone()),
        }
    }
}

/// Where a place of the source may stand after the passes: before and after a text inserted at it.
fn places(place: &Place, passes: &[EditMap]) -> Option<[Place; 2]> {
    let Place::Own(offset) = place else {
        return Some([place.clone(), place.clone()]);
    };
    let (mut before, mut after) = (*offset, *offset);
    for pass in passes {
        if pass.replaces(before) || pass.replaces(after) {
            return None;
        }
        (before, after) = (pass.before(before), pass.after(after));
    }
    Some([Place::Own(before), Place::Own(after)])
}

/// A target that a fix rewrote has no place to compare.
fn same_target(before: &Use, found: &Use, passes: &[EditMap]) -> bool {
    match (&before.target, &found.target) {
        (None, _) => true,
        (_, None) => false,
        (Some(own), Some(new)) => places(own, passes).is_none_or(|places| places.contains(new)),
    }
}

fn anchors_by_place<'r>(before: &'r References, passes: &[EditMap]) -> HashMap<Place, &'r Region> {
    before
        .anchors
        .iter()
        .flat_map(|anchor| {
            let places = places(&Place::Own(anchor.start), passes);
            let places = places.into_iter().flatten();
            places.map(move |place| (place, anchor))
        })
        .collect()
}

/// The references of `before` that the fixed document no longer resolves to the same target.
pub(super) fn lost_uses(
    before: &References,
    after: &References,
    passes: &[EditMap],
) -> Vec<LostUse> {
    // A file that is included twice has two uses at one place, in the same order before and after.
    let mut by_place = HashMap::<(Kind, Place), Vec<&Use>>::new();
    for found in after.uses.iter().rev() {
        let same = by_place.entry((found.kind, found.at.clone())).or_default();
        same.push(found);
    }
    let mut anchors = None;
    let mut lost = Vec::new();
    let mut moved = Vec::new();
    for own in &before.uses {
        let Some(places) = places(&own.at, passes) else {
            moved.push(own);
            continue;
        };
        let at = places[0].own();
        let found = places
            .iter()
            .find_map(|place| by_place.get_mut(&(own.kind, place.clone()))?.pop());
        if !found.is_some_and(|found| same_target(own, found, passes)) {
            let nested = |place: &Place| {
                let uses = by_place.get(&(Kind::NestedLink, place.clone()))?;
                uses.first()?.outer.as_ref()
            };
            let other = found.and_then(|found| found.target.as_ref());
            let taker = other
                .or_else(|| places.iter().find_map(nested))
                .and_then(|place| {
                    let anchors = anchors.get_or_insert_with(|| anchors_by_place(before, passes));
                    anchors.get(place).copied().cloned()
                });
            lost.push(LostUse::new(own, at, taker, found.is_none()));
        }
    }
    // A rewritten block has no offsets to follow, but the rewrite keeps each label in it.
    let mut left = HashMap::<(Kind, &Group), usize>::new();
    for found in by_place.values().flatten() {
        *left.entry((found.kind, &found.group)).or_default() += 1;
    }
    for own in moved {
        match left.get_mut(&(own.kind, &own.group)) {
            Some(count) if *count > 0 => *count -= 1,
            _ => lost.push(LostUse::new(own, own.at.own(), None, false)),
        }
    }
    lost
}

/// Text that no fix may touch, as disjoint regions in order.
#[derive(Clone, Default)]
pub(super) struct KeptText(Vec<Region>);

impl KeptText {
    pub(super) fn new(mut regions: Vec<Region>) -> Self {
        regions.sort_by_key(|own| own.start);
        let mut merged: Vec<Region> = Vec::with_capacity(regions.len());
        for next in regions {
            match merged.last_mut() {
                Some(last) if next.start < last.end => last.end = last.end.max(next.end),
                _ => merged.push(next),
            }
        }
        Self(merged)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn with(mut self, other: &Self) -> Self {
        self.0.extend(other.0.iter().cloned());
        Self::new(self.0)
    }

    fn holds(&self, offset: usize) -> bool {
        let regions = self.0.partition_point(|own| own.start <= offset);
        regions
            .checked_sub(1)
            .and_then(|last| self.0.get(last))
            .is_some_and(|own| own.end > offset)
    }

    /// The fix of a finding starts or ends in a region. That of a bullet is its marker, though the finding holds the
    /// whole item.
    pub(super) fn meets(&self, rule: &str, start: usize, end: usize) -> bool {
        let end = if rule == "djot-plus-bullet" {
            start + 1
        } else {
            end
        };
        self.holds(start) || (end > start && self.holds(end - 1))
    }

    /// The regions after a pass, or `None` where the pass rewrote a block around one.
    pub(super) fn moved(&self, pass: &EditMap) -> Option<Self> {
        let regions: Option<_> = self.0.iter().map(|own| pass.region(own)).collect();
        regions.map(Self::new)
    }
}

const MAX_EDGE: usize = 64;

/// A label with up to `width` bytes of its line on each side.
fn edge(source: &[u8], label: &Region, width: usize) -> Region {
    let in_line = |byte: &&u8| **byte != b'\n';
    let before = source.get(..label.start).unwrap_or_default();
    let after = source.get(label.end..).unwrap_or_default();
    let left = before.iter().rev().take(width).take_while(in_line).count();
    let right = after.iter().take(width).take_while(in_line).count();
    label.start - left..label.end + right
}

/// The labels that stay as they are. Keeping one keeps the labels of the references written inside it.
pub(super) struct KeptLabels {
    references: Rc<References>,
    labels: HashMap<Group, Vec<Region>>,
    groups: HashSet<Group>,
    /// Labels and headings that would take a reference over.
    takers: HashSet<Region>,
    /// How many bytes are kept on each side of a use, by its label.
    edges: HashMap<Region, usize>,
    widened: usize,
}

impl KeptLabels {
    pub(super) fn new(references: Rc<References>) -> Self {
        let mut labels = HashMap::<Group, Vec<Region>>::new();
        for own in &references.uses {
            labels
                .entry(own.group.clone())
                .or_insert_with(|| {
                    references
                        .targets
                        .get(&own.group)
                        .cloned()
                        .into_iter()
                        .collect()
                })
                .extend(own.label.clone());
        }
        Self {
            references,
            labels,
            groups: HashSet::new(),
            takers: HashSet::new(),
            edges: HashMap::new(),
            widened: 0,
        }
    }

    fn size(&self) -> usize {
        self.groups.len() + self.takers.len() + self.widened
    }

    fn widen(&mut self, label: &Region) {
        let width = self.edges.get(label).map_or(1, |width| width * 4);
        if width <= MAX_EDGE {
            self.edges.insert(label.clone(), width);
            self.widened += 1;
        }
    }

    /// Whether any of the text was not kept before. A lost use keeps its label, then the one that took it over, then more
    /// of the text around it; one in a link starts with the label of that link.
    pub(super) fn add(&mut self, lost: &[LostUse]) -> bool {
        let before = self.size();
        let (mut groups, mut takers, mut labels) = (Vec::new(), Vec::new(), Vec::new());
        for own in lost {
            let taker = own
                .taker
                .as_ref()
                .filter(|taker| !self.takers.contains(taker));
            let new_group = !self.groups.contains(&own.group);
            match taker {
                Some(taker) if own.in_link || !new_group => takers.push(taker),
                _ if new_group => groups.push(own.group.clone()),
                _ => labels.extend(&own.label),
            }
        }
        for taker in takers {
            if self.takers.insert(taker.clone()) {
                groups.extend(self.groups_within(taker));
            }
        }
        self.add_groups(groups);
        for label in labels {
            self.widen(label);
        }
        self.size() > before
    }

    pub(super) fn add_all(&mut self) -> bool {
        let before = self.size();
        self.add_groups(self.labels.keys().cloned().collect());
        self.takers.extend(self.references.anchors.iter().cloned());
        self.size() > before
    }

    pub(super) fn text(&self, source: &str) -> KeptText {
        let labels = self
            .groups
            .iter()
            .filter_map(|group| self.labels.get(group))
            .flatten();
        let edges = self
            .edges
            .iter()
            .map(|(label, width)| edge(source.as_bytes(), label, *width));
        KeptText::new(labels.chain(&self.takers).cloned().chain(edges).collect())
    }

    fn add_groups(&mut self, mut pending: Vec<Group>) {
        while let Some(group) = pending.pop() {
            if self.groups.contains(&group) {
                continue;
            }
            for label in self.labels.get(&group).into_iter().flatten() {
                pending.extend(self.groups_within(label));
            }
            self.groups.insert(group);
        }
    }

    /// The groups not kept yet of the references that start in a label.
    fn groups_within(&self, label: &Region) -> Vec<Group> {
        let uses = &self.references.uses;
        let place = |own: &Use| own.at.own().unwrap_or(usize::MAX);
        let first = uses.partition_point(|own| place(own) < label.start);
        uses.iter()
            .skip(first)
            .take_while(|own| place(own) < label.end)
            .filter(|own| !self.groups.contains(&own.group))
            .map(|own| own.group.clone())
            .collect()
    }
}
