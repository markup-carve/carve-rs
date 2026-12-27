//! The inline lists of a view for `render_diff`: what the HTML render drops or writes as text for another reason than
//! the type of a node.

use super::text::{Part, XrefLabel};
use super::{Filter, Parent, Place, Special, Text, comment_denied_link};
use crate::export::common::is_skipped_break;
use crate::html::{LinePart, breaks_dropped};
use crate::view::JsonTree;
use serde_json::{Value, json};
use std::collections::HashSet;

/// What the HTML render of a view reads beside its nodes.
#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    pub label: XrefLabel<'a>,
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

pub(super) fn is_break<T: JsonTree>(node: &T) -> bool {
    matches!(ty(node), "soft_break" | "hard_break")
}

/// The targets that tell whether a reference still finds its heading under the profile (C2-H-177).
pub(crate) struct Targets {
    /// The ids of the headings that the profile degrades.
    pub hidden: HashSet<String>,
    /// The keys of the link definitions.
    pub defined: HashSet<String>,
}

/// Read only at a reference to a fragment, so a caller can collect them there.
pub(crate) type TargetSource<'a> = &'a dyn std::ops::Deref<Target = Targets>;

/// Whether a link or an autolink stands below `node`. Without one nothing asks for the targets, which costs a walk of the
/// document.
fn holds_link<T: JsonTree>(node: &T) -> bool {
    let mut entries = node.entries().into_iter().flatten();
    entries.any(|(key, value)| {
        let mut items = value.items().unwrap_or_default().iter();
        key == "slots" && holds_link(value)
            || items.any(|item| match ty(item) {
                "" | "text" => false,
                kind => matches!(kind, "link" | "autolink") || holds_link(item),
            })
    })
}

/// C2-H-081, C2-H-085: whether the link `node` writes its anchor outside any link; an unresolved reference does not.
fn is_anchor<T: JsonTree>(node: &T, targets: TargetSource<'_>) -> bool {
    let Some(href) = sv(node, "href") else {
        return false;
    };
    let (Some(key), Some(id)) = (sv(node, "key"), href.strip_prefix('#')) else {
        return true;
    };
    targets.defined.contains(key) || !targets.hidden.contains(id)
}

impl Filter<'_> {
    /// C2-H-163: whether `node` is a refused link that is written as its text. Link text writes no anchor, so nothing in it
    /// is refused.
    pub(super) fn is_text_link<T: JsonTree>(&self, node: &T) -> bool {
        !self.in_link
            && self
                .denied
                .is_some_and(|policy| comment_denied_link(node, policy))
    }

    /// Walks an admitted node; the children of a link that writes its anchor are link text.
    pub(super) fn walk_admitted(&mut self, node: &mut Value, parent: Parent, depth: usize) {
        let outer = self.in_link;
        if parent.special == Some(Special::Link) && !outer && self.denied.is_some() {
            self.in_link = holds_link(node) && is_anchor(node, self.targets);
        }
        self.walk(node, parent, depth);
        if self.view.is_none() {
            self.in_link = outer;
            return;
        }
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

    /// Rewrites an inline list of the view before its nodes degrade. True where it writes nothing if only breaks are left
    /// of it then (C2-H-019).
    pub(super) fn leaf(&mut self, items: &mut Vec<Value>, place: Place) -> bool {
        let Some(view) = self.view else { return false };
        if items.is_empty() {
            return false;
        }
        let paragraph = matches!(place, Place::Paragraph);
        if paragraph && self.only_comments(items) {
            let gone = std::mem::replace(items, vec![nothing()]);
            self.lost
                .extend(gone.into_iter().filter(|node| !is_break(node)));
            return false;
        }
        // A refused link stands on its line, so the lines are read before it leaves the list.
        let empties = paragraph && breaks_dropped(items.iter().map(|node| self.line_part(node)));
        let commented = !self.admits("comment") && items.iter().any(|node| ty(node) == "comment");
        let hidden: Vec<bool> = if commented {
            let nested = matches!(place, Place::Nested);
            let refs: Vec<_> = items.iter().collect();
            let hides = |(at, node): (usize, &&_)| {
                ty(*node) == "comment" || is_break(*node) && is_skipped_break(&refs, at, nested)
            };
            refs.iter().enumerate().map(hides).collect()
        } else {
            Vec::new()
        };
        let mut hidden = hidden.into_iter();
        items.retain_mut(|node| {
            if hidden.next() == Some(true) {
                if !is_break(node) {
                    self.lost.push(std::mem::take(node));
                }
                return false;
            }
            let Some(text) = self.refused(node, view) else {
                return true;
            };
            let written = !text.is_empty();
            self.lost
                .push(std::mem::replace(node, part(Part::Text(text))));
            written
        });
        if items.is_empty() {
            items.push(nothing());
        }
        empties
    }

    /// What `node` is to its line if it writes nothing.
    fn line_part<T: JsonTree>(&self, node: &T) -> LinePart {
        match ty(node) {
            "soft_break" | "hard_break" => LinePart::Break,
            "comment" => LinePart::Comment,
            "critic_comment" if !self.admits("critic_comment") => LinePart::Comment,
            kind if !self.admits(kind) => LinePart::Gone,
            _ => LinePart::Empty,
        }
    }

    /// C2-H-163: the text of a refused destination.
    fn refused<T: JsonTree>(&self, node: &T, view: View<'_>) -> Option<String> {
        let policy = self.denied?;
        match ty(node) {
            "autolink"
                if !self.in_link
                    && !crate::html::url::allowed(sv(node, "href").unwrap_or(""), policy) =>
            {
                Some(sv(node, "text").or_else(|| sv(node, "href"))?.into())
            }
            "link" if self.is_text_link(node) => {
                let text = Text {
                    smart: true,
                    ..self.text
                };
                Some(text.text(
                    node.field("children").and_then(T::items).unwrap_or(&[]),
                    false,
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
