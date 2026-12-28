//! The lists of a supplied tree that lost their first nodes in a copy, and the paths between the two trees.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// How many nodes each list lost, by the path of the list in the supplied tree.
#[derive(Default, PartialEq, Eq)]
pub(super) struct LeadCuts(HashMap<String, usize>);

impl LeadCuts {
    pub(super) fn add(&mut self, list: String, count: usize) {
        if count > 0 {
            self.0.insert(list, count);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn count(&self, list: &str) -> usize {
        self.0.get(list).copied().unwrap_or(0)
    }

    /// The lists with their counts, each before the lists that hold it.
    pub(super) fn innermost_first(&self) -> Vec<(&str, usize)> {
        let mut lists: Vec<_> = self.0.iter().map(|(list, n)| (list.as_str(), *n)).collect();
        lists.sort_by_key(|(list, _)| std::cmp::Reverse(list.len()));
        lists
    }

    /// The paths of the nodes that the copy does not have.
    pub(super) fn removed(&self) -> HashSet<String> {
        let nodes = |(list, count): (&String, &usize)| {
            let list = list.clone();
            (0..*count).map(move |at| format!("{list}/{at}"))
        };
        self.0.iter().flat_map(nodes).collect()
    }

    /// The path in the supplied tree of a path in the copy.
    pub(super) fn supplied_path<'p>(&self, path: &'p str) -> Cow<'p, str> {
        if self.is_empty() {
            return Cow::Borrowed(path);
        }
        let mut supplied = String::new();
        for step in path.split('/').skip(1) {
            let step = match (self.count(&supplied), step.parse::<usize>()) {
                (count, Ok(at)) if count > 0 => Cow::Owned(at.saturating_add(count).to_string()),
                _ => Cow::Borrowed(step),
            };
            supplied.push('/');
            supplied.push_str(&step);
        }
        Cow::Owned(supplied)
    }

    /// The path in the copy of a path in the supplied tree, or `None` for a node that is not in the copy.
    pub(super) fn written_path(&self, path: &str) -> Option<String> {
        let (mut supplied, mut written) = (String::new(), String::new());
        for step in path.split('/').skip(1) {
            written.push('/');
            match (self.count(&supplied), step.parse::<usize>()) {
                (count, Ok(at)) if count > 0 => {
                    written.push_str(&at.checked_sub(count)?.to_string());
                }
                _ => written.push_str(step),
            }
            supplied.push('/');
            supplied.push_str(step);
        }
        Some(written)
    }
}
