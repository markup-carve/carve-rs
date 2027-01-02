//! The definitions that a document transform took out of an include, where it put the blocks of the include in its place.
//! It may have edited them there, and a copy that still names the file is to read what they say now (C2-N-092).

use super::files::data_mut;
use crate::ast::owned::{Document, Node};
use crate::ast::preorder::{View, Walk};
use crate::resolve::files::{COPY_FILE, INCLUDE, MOVED, RESTORED, copy_number, name_file};
use std::collections::{HashMap, HashSet, VecDeque};

type Name = (&'static str, String);
/// Start and end in the file.
type Span = (u32, u32);

/// What tells a definition from others.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Print {
    name: Name,
    span: Option<Span>,
    content: Option<u64>,
}

/// A definition that stands directly in a file, by the number of the file.
#[derive(Debug)]
struct Defined {
    file: usize,
    print: Print,
    /// The include of the file is one that the transform does not get.
    restored: bool,
    /// For a definition of such a file, the definition that it became in an earlier transform, by its number among the others.
    moved: Option<usize>,
}

/// How closely two definitions have to agree, the closest first.
#[derive(Clone, Copy)]
enum Level {
    /// Edited or not, where only the order tells equal ones of a file apart.
    Alike,
    Same,
    Edited,
    Shifted,
    /// Edited and without a position.
    Bare,
}

impl Level {
    const ALL: [Self; 5] = [Self::Alike, Self::Same, Self::Edited, Self::Shifted, Self::Bare];

    /// Whether equal text was compared. Else only the order and the number of the nodes tell.
    const fn tells_nodes_apart(self) -> bool {
        matches!(self, Self::Same | Self::Shifted)
    }

    /// Whether as many edited definitions can be paired in order. `same` tells that all said the same before.
    const fn pairs_up(self, before: usize, after: usize, same: bool) -> bool {
        match self {
            Self::Alike => before == after && before > 1 && same,
            _ => before == after || (before > after && same),
        }
    }

    /// What two definitions share at this level. `None` where it tells nothing.
    fn of(self, print: &Print, now: bool) -> Option<Print> {
        let (span, content) = match self {
            Self::Same => (print.span, print.content),
            Self::Alike | Self::Edited => (Some(print.span?), None),
            Self::Shifted => (None, print.content),
            Self::Bare if now && print.span.is_some() => return None,
            Self::Bare => (None, None),
        };
        let name = print.name.clone();
        Some(Print { name, span, content })
    }
}

fn name(n: &Node) -> Option<Name> {
    let key = match n {
        Node::Footnote(x) => &x.key,
        Node::LinkReferenceDefinition(x) => &x.key,
        Node::AbbreviationDef(x) => &x.key,
        _ => return None,
    };
    Some((n.type_name(), key.to_string()))
}

/// The definitions of a view in document order.
#[derive(Debug, Default)]
pub(super) struct Definitions {
    all: Vec<Defined>,
}

impl Definitions {
    pub(super) fn of(view: &Document, content: impl Fn(&Node) -> u64) -> Self {
        Self::read(view, content).0
    }

    /// The definitions, the node of each, and the numbers of the files.
    fn read(view: &Document, content: impl Fn(&Node) -> u64) -> (Self, Vec<&Node>, HashSet<usize>) {
        let (mut all, mut nodes, mut files) = (Vec::new(), Vec::new(), HashSet::from([0]));
        let mut walk = Walk::new(&view.children, (Some(0), false));
        while let Some((n, (file, restored))) = walk.next() {
            if let (Some(file), Some(name)) = (file, name(n)) {
                let span = n.pos().map(|pos| (pos.start_offset, pos.end_offset));
                let content = Some(content(n));
                let moved = copy_number(n.data(), MOVED);
                all.push(Defined { file, print: Print { name, span, content }, restored, moved });
                nodes.push(n);
            }
            let include = matches!(n, Node::Include(_)).then(|| n.data()).flatten();
            let inside = copy_number(include, INCLUDE);
            files.extend(inside);
            let restored = restored || copy_number(include, RESTORED).is_some();
            walk.enter(n, View::All, &(inside, restored));
        }
        (Self { all }, nodes, files)
    }

    /// Finds each of these definitions in the `view` that a transform returned.
    pub(super) fn moved<'n>(&self, view: &'n Document, content: impl Fn(&Node) -> u64) -> Moved<'n> {
        let (now, nodes, files) = Self::read(view, content);
        let mut pairs = Pairs {
            of: vec![None; self.all.len()],
            taken: vec![false; now.all.len()],
        };
        for level in Level::ALL {
            if level.tells_nodes_apart() {
                // What a file that is still there defines stays in it.
                pairs.find(self, &now, level, |own| files.contains(&own.file).then_some(Some(own.file)));
                pairs.find(self, &now, level, |own| (!files.contains(&own.file)).then_some(None));
            } else {
                pairs.find_edited(self, &now, level, &files);
            }
        }
        pairs.follow(self);
        let mut found: HashMap<usize, Vec<Option<usize>>> = HashMap::new();
        for (own, pair) in self.all.iter().zip(pairs.of) {
            found.entry(own.file).or_default().push(pair);
        }
        let mut first = HashMap::new();
        for (at, own) in now.all.iter().enumerate() {
            first.entry((own.file, own.print.name.clone())).or_insert(at);
        }
        let gone = self.all.iter().filter(|own| !files.contains(&own.file));
        let gone = gone.map(|own| (own.file, own.print.name.clone())).collect();
        Moved { nodes, now, found, first, gone }
    }
}

struct Pairs {
    of: Vec<Option<usize>>,
    taken: Vec<bool>,
}

impl Pairs {
    /// Pairs what agrees at `level` in document order. `scope` gives the file to look in, `None` inside for any, and takes
    /// only the definitions of this turn.
    fn find(&mut self, old: &Definitions, now: &Definitions, level: Level, scope: impl Fn(&Defined) -> Option<Option<usize>>) {
        let wanted = old.all.iter().zip(&mut self.of).filter(|(own, pair)| !own.restored && pair.is_none());
        let wanted: Vec<_> = wanted
            .filter_map(|(own, pair)| Some((scope(own)?, level.of(&own.print, false)?, pair)))
            .collect();
        let Some(whole) = wanted.first().map(|(file, ..)| file.is_none()) else {
            return;
        };
        let mut open: HashMap<_, VecDeque<usize>> = HashMap::new();
        for (at, own) in now.all.iter().enumerate() {
            if self.taken.get(at) == Some(&false)
                && let Some(print) = level.of(&own.print, true)
            {
                open.entry(((!whole).then_some(own.file), print)).or_default().push_back(at);
            }
        }
        for (file, print, pair) in wanted {
            *pair = open.get_mut(&(file, print)).and_then(VecDeque::pop_front);
            if let Some(taken) = pair.and_then(|at| self.taken.get_mut(at)) {
                *taken = true;
            }
        }
    }

    /// Pairs edited definitions in document order, where none is new, and none is gone unless all said the same before. Else a
    /// file could get what another says.
    fn find_edited(&mut self, old: &Definitions, now: &Definitions, level: Level, files: &HashSet<usize>) {
        let mut open: HashMap<Print, (Vec<usize>, Vec<usize>)> = HashMap::new();
        for (at, own) in old.all.iter().enumerate().filter(|(_, own)| !own.restored) {
            if self.of.get(at) == Some(&None)
                && let Some(print) = level.of(&own.print, false)
            {
                open.entry(print).or_default().0.push(at);
            }
        }
        for (at, own) in now.all.iter().enumerate() {
            if self.taken.get(at) == Some(&false)
                && let Some(print) = level.of(&own.print, true)
            {
                open.entry(print).or_default().1.push(at);
            }
        }
        let content = |at: &usize| old.all.get(*at).map(|own| own.print.content);
        for (before, after) in open.into_values() {
            let same = before.iter().all(|at| content(at) == before.first().and_then(content));
            let file = |list: &Definitions, at: usize| list.all.get(at).map(|own| own.file);
            let same = match level {
                Level::Alike => same && before.iter().zip(&after).all(|(own, at)| file(old, *own) == file(now, *at)),
                _ => same,
            };
            if !level.pairs_up(before.len(), after.len(), same) {
                continue;
            }
            for (own, at) in before.into_iter().zip(after) {
                let stays = file(old, own).filter(|own| files.contains(own));
                if (stays.is_none() || stays == file(now, at))
                    && let (Some(pair), Some(taken)) = (self.of.get_mut(own), self.taken.get_mut(at))
                {
                    (*pair, *taken) = (Some(at), true);
                }
            }
        }
    }
}

impl Pairs {
    /// A definition of a file that an earlier transform took apart is now what the one that it became then is.
    fn follow(&mut self, old: &Definitions) {
        let others: Vec<_> = old.all.iter().zip(self.of.clone()).filter(|(own, _)| !own.restored).collect();
        for (own, slot) in old.all.iter().zip(&mut self.of) {
            if let Some((became, pair)) = own.moved.and_then(|at| others.get(at))
                && became.print.name == own.print.name
            {
                *slot = *pair;
            }
        }
    }
}

/// Where the definitions stand after a transform.
pub(super) struct Moved<'n> {
    nodes: Vec<&'n Node>,
    now: Definitions,
    /// For each definition of a file, in order, what it is now.
    found: HashMap<usize, Vec<Option<usize>>>,
    /// The definition that a lookup in a file finds.
    first: HashMap<(usize, Name), usize>,
    /// What the files that are gone defined.
    gone: HashSet<(usize, Name)>,
}

impl Moved<'_> {
    /// The definitions of the file with the `number`, as the transform left them. `around` are the files around it, the
    /// closest first. A note that a lookup finds further out is left out,
    /// since it would be written twice.
    pub(super) fn restored(&self, number: usize, own: &[Node], around: &[usize]) -> Vec<Node> {
        let pairs = self.found.get(&number).map_or(&[][..], Vec::as_slice);
        let mut notes: HashMap<Name, bool> = HashMap::new();
        let mut kept = Vec::new();
        for (at, n) in own.iter().enumerate() {
            let pair = pairs.get(at).copied().flatten();
            // The first note of a key decides, as one behind it must not take its place.
            if let (Node::Footnote(_), Some(name)) = (n, name(n))
                && *notes.entry(name.clone()).or_insert_with(|| self.found_around(&name, pair, around))
            {
                continue;
            }
            let now = pair.and_then(|at| Some((at, *self.nodes.get(at)?)));
            let mut node = now.map_or(n, |(_, now)| now).clone();
            if let Some(data) = data_mut(&mut node) {
                if let Some((at, _)) = now {
                    name_file(data, MOVED, at);
                } else if let Some(named) = data.as_mut().and_then(|data| data.get_mut(COPY_FILE)?.as_object_mut()) {
                    // The number counts the definitions of an earlier view.
                    named.remove(MOVED);
                }
            }
            kept.push(node);
        }
        kept
    }

    fn found_around(&self, name: &Name, pair: Option<usize>, around: &[usize]) -> bool {
        let Some(pair) = pair else {
            return false;
        };
        let content = |at: usize| self.now.all.get(at).map(|own| own.print.content);
        for file in around {
            let place = (*file, name.clone());
            // That file comes back as well.
            if self.gone.contains(&place) {
                return false;
            }
            if let Some(first) = self.first.get(&place) {
                return *first == pair || content(*first) == content(pair);
            }
        }
        false
    }
}
