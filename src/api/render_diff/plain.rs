//! A changed node outside the profile: it writes its text without an element (C2-H-165), so there is none to hold the
//! marks.

use super::link::Pair;
use super::{Diff, Error, Kind, Source, Step, children, kind};
use crate::options::Profile;

/// The node that holds each node rendered inside one the profile writes as plain text.
#[derive(Clone)]
pub(super) enum PlainNode {
    Span,
    /// A refused destination, so the link writes its text alone.
    Link(String),
}

impl Diff<'_> {
    /// Marks the text of a pair that writes no element: outside the profile, a refused link under `comment`, or inside
    /// such a node. `None` for a pair that has one.
    pub(super) fn paired_plain_text(&self, pair: Pair<'_>) -> Result<Option<String>, Error> {
        let Pair { old: a, next: b } = pair;
        let outer = self.plain.borrow().clone();
        let profile = self.opts.profile;
        // C2-H-081: link text unwraps a link, whatever its destination.
        let refuses = profile == Profile::Comment && self.link_notes.borrow().is_none();
        let writes_text = |node| {
            outer.is_some()
                || !crate::html::profile::admits(profile, kind(node), false)
                || refuses
                    && crate::export::profile::comment_denied_link(node, &self.opts.url_policy)
        };
        if !writes_text(b) {
            return Ok(None);
        }
        // A changed definition can refuse the new destination alone.
        if !writes_text(a) {
            return self.replaced_inline(pair).map(Some);
        }
        // A citation group holds no inline nodes, and an extension with a fallback writes that and not its children.
        if kind(b) == "citation_group" || b.get("fallback").is_some() {
            return self
                .same_inline(Step {
                    kind: Kind::Same,
                    old: Some(a),
                    next: Some(b),
                })
                .map(Some);
        }
        // An index entry in a refused link gives no text.
        if self.inline_fragment(Source::Next, b)?.is_empty()
            && self.inline_fragment(Source::Deleted, a)?.is_empty()
        {
            return Ok(Some(String::new()));
        }
        let held = outer.clone().unwrap_or_else(|| match b["href"].as_str() {
            Some(href) if kind(b) == "link" => PlainNode::Link(href.to_string()),
            _ => PlainNode::Span,
        });
        self.plain.replace(Some(held));
        let text = self.inlines(children(a), children(b));
        self.plain.replace(outer);
        text.map(Some)
    }
}
