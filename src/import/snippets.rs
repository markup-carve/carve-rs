//! C2-H-215 to C2-H-217: the snippet carriers of a `roundtrip` render, read
//! back as snippet uses.

use super::attrs::is_block_element;
use super::dom::{Dom, Id};
use super::value::{Value, obj};
use super::{Code, Cx};
use std::collections::HashSet;

struct Carrier {
    n: String,
    block: bool,
    name: String,
}

/// `N:MODE:$NAME`, `N` a decimal ordinal without a leading zero.
fn parse(value: &str) -> Option<Carrier> {
    let (n, rest) = value.split_once(':')?;
    let (mode, name) = rest.split_once(':')?;
    let name = name.strip_prefix('$')?;
    let ordinal = n.bytes().all(|b| b.is_ascii_digit()) && !n.starts_with('0') && !n.is_empty();
    let block = match mode {
        "inline" => false,
        "block" => true,
        _ => return None,
    };
    (ordinal && crate::snippet::is_name(name)).then(|| Carrier {
        n: n.to_string(),
        block,
        name: name.to_string(),
    })
}

/// The elements whose carrier the import reads as a snippet use. `leaves` names the paragraphs that a later pass turns
/// into something else. Of carriers with one ordinal only the first the reader comes to is a use, and only the reader
/// knows which it reaches, so `trial` then imports a copy.
pub(super) fn snippet_uses(
    dom: &Dom,
    leaves: impl Fn(&Dom, Id) -> bool,
    trial: impl Fn(Dom) -> HashSet<Id>,
) -> HashSet<Id> {
    let mut uses = HashSet::new();
    let mut ordinals = HashSet::new();
    let mut repeats = false;
    for id in 0..dom.nodes.len() {
        let Some(carrier) = dom.attr(id, "data-carve-snippet").and_then(parse) else {
            continue;
        };
        let fits = if carrier.block {
            dom.is(id, "p") && !leaves(dom, id)
        } else {
            !is_block_element(dom, id)
        };
        if fits {
            uses.insert(id);
        }
        repeats |= !ordinals.insert(carrier.n);
    }
    if repeats { trial(dom.clone()) } else { uses }
}

/// The carriers an import of `dom` accepts.
pub(super) fn accepted_carriers(dom: Dom, raw_html: bool) -> HashSet<Id> {
    let mut cx = Cx::new(dom, raw_html);
    let top = cx.kids(cx.dom.root);
    super::notes::collect(&mut cx, &top);
    super::template::collect(&mut cx, &top);
    cx.ranged = super::inline::ranged_comments(&mut cx);
    cx.accepted_snippet_ids = Some(HashSet::new());
    if let Some(&first) = top.first() {
        super::blocks::flow(&mut cx, &top, first, super::blocks::Reader::DocumentChild);
    }
    cx.accepted_snippet_ids.unwrap_or_default()
}

impl Cx {
    /// An inline carrier `accepted` would take, which imports to a use whatever the element's treatment.
    pub(crate) fn carries_inline_snippet(&self, id: Id) -> bool {
        self.dom
            .attr(id, "data-carve-snippet")
            .and_then(parse)
            .is_some_and(|c| !c.block && !self.taken_ordinal(id, &c))
    }

    fn taken_ordinal(&self, id: Id, carrier: &Carrier) -> bool {
        self.probe_accepted.as_ref().map_or_else(
            || self.snippet_ordinals.contains(&carrier.n),
            |accepted| !accepted.contains(&id),
        )
    }

    /// C2-H-217: the scope carrier beside an accepted carrier reports the lost include.
    pub(crate) fn snippet_scope(&mut self, id: Id) {
        let Some(scope) = self.dom.attr(id, "data-carve-snippet-scope") else {
            return;
        };
        if scope != "include" {
            return self.ignored_carrier(
                id,
                "data-carve-snippet-scope",
                "the value is not include",
            );
        }
        self.report(
            id,
            Code::SnippetScopeLoss,
            "The snippet came from an included file; its definition reads back into this document",
        );
    }

    /// C2-H-186: the use an element with `data-carve-snippet` stands for, in a slot of `block`.
    fn accepted(&mut self, id: Id, block: bool) -> Option<Carrier> {
        let value = self.dom.attr(id, "data-carve-snippet")?.to_string();
        let carrier = parse(&value);
        let fault = match &carrier {
            None => Some("the value is not N:MODE:$NAME".to_string()),
            Some(c) if c.block != block => Some(format!(
                "the mode {} does not match a slot of {}",
                if c.block { "block" } else { "inline" },
                if block { "blocks" } else { "inline content" }
            )),
            Some(c) if self.taken_ordinal(id, c) => {
                Some("another carrier holds the same ordinal".to_string())
            }
            Some(_) => None,
        };
        if let Some(fault) = fault {
            self.ignored_carrier(id, "data-carve-snippet", &fault);
            if self.dom.has(id, "data-carve-snippet-scope") {
                self.ignored_carrier(
                    id,
                    "data-carve-snippet-scope",
                    "no snippet carrier is read here",
                );
            }
            return None;
        }
        let carrier = carrier?;
        self.snippet_ordinals.insert(carrier.n.clone());
        if let Some(accepted) = self.accepted_snippet_ids.as_mut() {
            accepted.insert(id);
        }
        self.snippet_scope(id);
        Some(carrier)
    }

    pub(crate) fn inline_snippet(&mut self, id: Id) -> Option<Vec<Value>> {
        if !self.dom.has(id, "data-carve-snippet") {
            return None;
        }
        let c = self.accepted(id, false)?;
        Some(vec![
            obj! { "type" => "snippet_use", "name" => c.name, "mode" => "inline" },
        ])
    }

    pub(crate) fn block_snippet(&mut self, id: Id) -> Option<Vec<Value>> {
        if !self.dom.has(id, "data-carve-snippet") {
            return None;
        }
        if !self.dom.is(id, "p") {
            self.ignored_carrier(
                id,
                "data-carve-snippet",
                "a block use is read only from a paragraph",
            );
            return None;
        }
        let c = self.accepted(id, true)?;
        Some(vec![
            obj! { "type" => "snippet_use", "name" => c.name, "mode" => "block" },
        ])
    }

    /// C2-H-217: a note reference whose `data-carve-snippet-mark` names an accepted use is dropped.
    pub(crate) fn dropped_mark(&mut self, id: Id) -> bool {
        let Some(mark) = self.dom.attr(id, "data-carve-snippet-mark") else {
            return false;
        };
        if self.snippet_ordinals.contains(mark) {
            return true;
        }
        self.ignored_carrier(
            id,
            "data-carve-snippet-mark",
            "the value is no ordinal of a snippet use",
        );
        false
    }
}
