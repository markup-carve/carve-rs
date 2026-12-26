//! The inline lists of a view for `render_diff`: what the HTML render drops or writes as text for another reason than
//! the type of a node.

use super::text::{Part, XrefLabel};
use super::{Filter, Parent, Place, Text, comment_denied_link};
use crate::export::common::is_skipped_break;
use crate::view::JsonTree;
use serde_json::{Value, json};
use std::collections::HashSet;

/// What the HTML render of a view reads beside its nodes.
#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    pub label: XrefLabel<'a>,
    /// The ids of the headings that the profile degrades, so a reference to one is unresolved (C2-H-177).
    pub hidden: &'a HashSet<String>,
    /// The keys of the link definitions.
    pub defined: &'a HashSet<String>,
}

fn ty<T: JsonTree>(node: &T) -> &str {
    sv(node, "type").unwrap_or("")
}

fn sv<'n, T: JsonTree>(node: &'n T, key: &str) -> Option<&'n str> {
    node.field(key).and_then(T::string)
}

/// The node a piece of degraded text makes: a mark is an atom that writes its text and joins no other.
pub(super) fn part(part: Part) -> Value {
    match part {
        Part::Text(value) => json!({ "type": "text", "value": value }),
        Part::Mark(value) => json!({ "type": "literal_inline", "value": value }),
    }
}

/// Stands for content that writes nothing: a paragraph of comments alone has no element (C2-H-019).
pub(super) fn nothing() -> Value {
    json!({ "type": "comment", "form": "braced", "value": "" })
}

fn is_break<T: JsonTree>(node: &T) -> bool {
    matches!(ty(node), "soft_break" | "hard_break")
}

impl View<'_> {
    /// C2-H-081: an unresolved reference writes its text outside any link.
    pub(super) fn is_anchor<T: JsonTree>(&self, node: &T) -> bool {
        let defined = || sv(node, "key").is_some_and(|key| self.defined.contains(key));
        ty(node) == "link"
            && sv(node, "href").is_some_and(|href| {
                defined()
                    || !href
                        .strip_prefix('#')
                        .is_some_and(|id| self.hidden.contains(id))
            })
    }
}

impl Filter<'_> {
    /// Walks an admitted node of the view.
    pub(super) fn walk_view(
        &mut self,
        node: &mut Value,
        parent: Parent,
        depth: usize,
        view: View<'_>,
    ) {
        let outer = self.in_link;
        self.in_link |= view.is_anchor(node);
        self.walk(node, parent, depth);
        let slots = node
            .get_mut("slots")
            .and_then(|slots| slots.as_object_mut());
        for items in slots
            .into_iter()
            .flat_map(serde_json::Map::values_mut)
            .filter_map(|items| items.as_array_mut())
        {
            // A slot starts its own body.
            self.nodes(items, 0, parent.axis("slots", items));
        }
        self.in_link = outer;
        // A lone image or equation that the profile writes as text makes no paragraph of its role.
        let alone = sv(node, "role")
            .is_none_or(|role| super::children(node).iter().any(|child| ty(child) == role));
        if !alone && let Some(fields) = node.as_object_mut() {
            fields.remove("role");
        }
    }

    /// Rewrites an inline list of the view before its nodes degrade.
    pub(super) fn leaf(&mut self, items: &mut Vec<Value>, place: Place) {
        let Some(view) = self.view else { return };
        for node in items.iter_mut() {
            if let Some(text) = self.refused(node, view) {
                self.lost
                    .push(std::mem::replace(node, part(Part::Text(text))));
            }
        }
        if matches!(place, Place::Paragraph) && self.only_comments(items) {
            let gone = std::mem::replace(items, vec![nothing()]);
            self.lost
                .extend(gone.into_iter().filter(|node| !is_break(node)));
            return;
        }
        if self.admits("comment") || !items.iter().any(|node| ty(node) == "comment") {
            return;
        }
        let refs: Vec<_> = items.iter().collect();
        let nested = matches!(place, Place::Nested);
        let written: Vec<bool> = (0..refs.len())
            .map(|at| {
                refs.get(at).is_some_and(|&node| {
                    ty(node) != "comment"
                        && !(is_break(node) && is_skipped_break(&refs, at, nested))
                })
            })
            .collect();
        let mut written = written.into_iter();
        let dropped = items.extract_if(.., |_| !written.next().unwrap_or(true));
        self.lost.extend(dropped.filter(|node| !is_break(node)));
        if items.is_empty() {
            items.push(nothing());
        }
    }

    /// C2-H-163: the text of a refused destination. Link text writes no anchor, so nothing in it is refused.
    fn refused<T: JsonTree>(&self, node: &T, view: View<'_>) -> Option<String> {
        let policy = self.denied?;
        match ty(node) {
            "autolink" if !crate::html::url::allowed(sv(node, "href").unwrap_or(""), policy) => {
                Some(sv(node, "text").or_else(|| sv(node, "href"))?.into())
            }
            "link"
                if !self.in_link && view.is_anchor(node) && comment_denied_link(node, policy) =>
            {
                let text = Text {
                    smart: true,
                    ..self.text
                };
                Some(text.text(
                    node.field("children").and_then(T::items).unwrap_or(&[]),
                    true,
                    Some(view.label),
                ))
            }
            _ => None,
        }
    }

    /// C2-H-019, C2-H-069: comments and breaks alone, each hard break one that a comment line takes with it.
    fn only_comments<T: JsonTree>(&self, nodes: &[T]) -> bool {
        let critic = !self.admits("critic_comment");
        let comment = |node: &T| {
            ty(node) == "comment" && !self.admits("comment")
                || critic && ty(node) == "critic_comment"
        };
        let last = nodes.iter().rposition(is_break);
        nodes.iter().any(comment)
            && nodes.iter().enumerate().all(|(at, node)| {
                comment(node)
                    || ty(node) == "soft_break"
                    || ty(node) == "hard_break"
                        && (at > 0 && nodes.get(at - 1).is_some_and(comment)
                            || last == Some(at) && nodes.get(at + 1).is_some())
            })
    }

    fn admits(&self, kind: &str) -> bool {
        super::row_admits(self.row, kind, false)
    }
}
