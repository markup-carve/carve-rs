//! Which constructs of a source the tree does not hold. Of several equal ones, those stay that the tree holds.

use super::order::OrderPair;
use super::{Construct, Constructs, Expected, Mark, Origin, Part};
use std::collections::{HashMap, HashSet};

/// How many letters behind a construct still tell it where a loss changes the later ones.
const NEAR: usize = 2;

/// For each node that points at something, whether it is one that the tree holds.
type Held = HashMap<usize, bool>;

/// What a node points at, by its type: the key of a reference, else the target that it spells itself.
pub(super) fn pointer_of(construct: &Construct) -> Option<String> {
    match (construct.part, &construct.label) {
        (Part::Target, _) => Some(format!("{} {}", construct.ty, construct.key)),
        (Part::Node, Some(label)) if construct.is_reference() => {
            Some(format!("{} to {label}", construct.ty))
        }
        _ => None,
    }
}

fn near(context: &str) -> String {
    context.chars().take(NEAR).collect()
}

impl Expected {
    pub(super) fn add_context(&mut self, context: String, key: String) {
        self.contexts.insert((near(&context), key.clone()));
        self.contexts.insert((context, key));
    }

    /// The constructs of `found` that the tree does not hold, and how many of the tree `found` lacks.
    pub(super) fn compare(
        &self,
        Constructs { found, order, .. }: Constructs,
        source: &str,
    ) -> (Vec<Construct>, usize) {
        let orders = OrderPair::of(&self.order, &order);
        let mut pointing = Vec::new();
        let mut by_key: HashMap<String, Vec<Construct>> = HashMap::new();
        for mut construct in found.into_iter().filter(|c| c.part != Part::Reference) {
            // Its target acts on the page, and that one is not counted.
            construct.active |= self.is_defined(&construct);
            if let Some(pointer) = pointer_of(&construct) {
                pointing.push((pointer, construct.place, self.rank(&construct)));
            }
            by_key
                .entry(construct.key.clone())
                .or_default()
                .push(construct);
        }
        self.code_blocks
            .get_or_init(|| by_key.get("code_block").map_or(0, Vec::len));
        let lacks = |(key, &wanted): (&String, &usize)| {
            wanted.saturating_sub(by_key.get(key).map_or(0, Vec::len))
        };
        let missing = self.counts.iter().map(lacks).sum();
        let (targets, others): (Vec<_>, Vec<_>) = by_key
            .into_iter()
            .partition(|(_, same)| same.first().is_some_and(|c| c.part == Part::Target));
        let surplus = |groups: Vec<(String, Vec<Construct>)>, held: &Held| -> Vec<Construct> {
            let groups = groups.into_iter();
            groups
                .flat_map(|(key, same)| self.surplus(&key, same, &orders, held))
                .collect()
        };
        let mut live = surplus(targets, &Held::new());
        let held = self.held(pointing, &live.iter().map(|c| c.place).collect());
        live.extend(surplus(others, &held));
        live.retain(|c| self.comes_from_text(c) && (c.active || !self.is_reported(c, source)));
        (live, missing)
    }

    /// Whether `construct` is a reference to a definition of the tree. One without a definition is shown as text.
    fn is_defined(&self, construct: &Construct) -> bool {
        let label = construct.label.as_ref();
        construct.is_reference() && label.is_some_and(|label| self.definitions.contains(label))
    }

    /// Whether the tree holds each of the nodes `pointing` at something, given with its place and its distance. Those in
    /// `live` come last.
    fn held(&self, pointing: Vec<(String, usize, usize)>, live: &HashSet<usize>) -> Held {
        let mut groups: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
        for (pointer, place, distance) in pointing {
            let rank = if live.contains(&place) { 4 } else { distance };
            groups.entry(pointer).or_default().push((rank, place));
        }
        let mut held = Held::new();
        for (pointer, mut nodes) in groups {
            nodes.sort_by_key(|(rank, _)| *rank);
            let wanted = self.pointers.get(&pointer).copied().unwrap_or_default();
            let ranked = nodes.into_iter().enumerate();
            held.extend(ranked.map(|(at, (_, place))| (place, at < wanted)));
        }
        held
    }

    /// Which of the constructs that point at one thing the tree holds first: those in a copied source, else the ones with
    /// the least distance.
    fn rank(&self, construct: &Construct) -> usize {
        if construct.origin == Origin::Copied {
            0
        } else {
            self.distance(construct) + 1
        }
    }

    /// 0 where the tree holds `construct` before the same letters, 1 where only the first ones are the same, else 2.
    fn distance(&self, construct: &Construct) -> usize {
        let is_known = |context: String| self.contexts.contains(&(context, construct.key.clone()));
        if is_known(construct.context.clone()) {
            0
        } else if is_known(near(&construct.context)) {
            1
        } else {
            2
        }
    }

    /// How many constructs of `key` can stay. A fence in a math span gives a code block that stays; an escape gives none.
    fn allowed(&self, key: &str) -> usize {
        let is_fenced = key == "code_block"
            && self.marks.contains(&Mark::CodeFenceInValue)
            && !self.marks.contains(&Mark::CodeFenceInText);
        let first = self.code_blocks.get().copied().filter(|_| is_fenced);
        self.count(key).max(first.unwrap_or_default())
    }

    fn surplus(
        &self,
        key: &str,
        mut same: Vec<Construct>,
        orders: &OrderPair<'_>,
        held: &Held,
    ) -> Vec<Construct> {
        let mut wanted = self.allowed(key);
        let all = same.len();
        same.retain(|c| c.origin != Origin::Copied);
        wanted = wanted.saturating_sub(all - same.len());
        if wanted == 0 {
            return same;
        }
        // The node of the tree that holds the same one can be lost.
        let is_at_text: Vec<bool> = same.iter().map(|c| orders.is_at_text(c)).collect();
        if is_at_text.contains(&true) {
            let mut at_text = is_at_text.into_iter();
            same.retain(|_| at_text.next() == Some(true));
            return same;
        }
        // The tree can have lost another node of the type, and then a reference that a text spells stands in its place.
        if same.len() <= wanted {
            same.retain(|c| self.is_defined(c) && held.get(&c.place) == Some(&false));
            return same;
        }
        // The same construct stands in the tree too: the one at another type of node is the new one, else the one with
        // another target, else the one before other letters, else the last one.
        let is_elsewhere = |c: &Construct| !self.typed.contains(&(c.ty.clone(), c.key.clone()));
        if same.iter().any(is_elsewhere) {
            same.retain(is_elsewhere);
            return same;
        }
        same.sort_by_key(|c| match (held.get(&c.place), self.distance(c)) {
            (Some(false), _) => 4,
            (_, 0) => 0,
            (Some(true), _) => 1,
            (None, distance) => distance + 1,
        });
        same.split_off(wanted)
    }
}
