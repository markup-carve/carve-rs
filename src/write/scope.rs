//! What a document defines for the content of one of its nodes, where that
//! content is written or read on its own (C2-X-026, C2-W-089).

use super::node::{children, for_each_slot, has, s, text};
use crate::ast::NodeKind;
use crate::ast::{Node, owned};
use crate::view::{V, json_any};
use crate::write::grammar::ch;
use crate::write::node::kind;
use serde_json::Value;
use std::cell::Cell;
use std::collections::HashSet;
use std::sync::Arc;

/// The link keys of a document, shared by the nested writes of its source bodies.
pub(crate) type LinkKeys = Arc<HashSet<String>>;

/// The expansion of each term (C2-I-098), sorted by term.
pub(crate) type Terms = Arc<Vec<(String, String)>>;

#[derive(Debug, Clone, Default)]
pub(crate) struct SourceScope {
    pub abbreviations: Terms,
    pub link_keys: LinkKeys,
    pub div_matchers: Arc<Vec<String>>,
    pub named_divs: Option<Arc<HashSet<usize>>>,
    /// One use of one file: an include read twice gives two.
    pub occurrence: Arc<()>,
}

/// A definition that decides how the content of other nodes is read.
#[derive(Clone)]
pub(crate) enum Definition {
    Link(String),
    Term(String, String),
}

impl Definition {
    pub fn of_view(node: V<'_>) -> Option<Self> {
        let field = |key| s(node, key).unwrap_or("").to_string();
        match kind(node) {
            NodeKind::LinkReferenceDefinition => Some(Self::Link(field("key"))),
            NodeKind::AbbreviationDef => Some(Self::Term(field("key"), field("expansion"))),
            _ => None,
        }
    }

    pub fn of_json(node: &Value) -> Option<Self> {
        Self::of_view(V::Json(node))
    }

    pub fn of_owned(node: &owned::Node) -> Option<Self> {
        match node {
            owned::Node::LinkReferenceDefinition(d) => Some(Self::Link(d.key.to_string())),
            owned::Node::AbbreviationDef(d) => {
                Some(Self::Term(d.key.to_string(), d.expansion.to_string()))
            }
            _ => None,
        }
    }

    pub fn of_arena(node: &Node<'_>) -> Option<Self> {
        match node {
            Node::LinkReferenceDefinition(d) => Some(Self::Link(d.key.to_string())),
            Node::AbbreviationDef(d) => {
                Some(Self::Term(d.key.to_string(), d.expansion.to_string()))
            }
            _ => None,
        }
    }
}

impl SourceScope {
    pub fn is_empty(&self) -> bool {
        self.abbreviations.is_empty() && self.link_keys.is_empty()
    }

    pub fn new(definitions: impl IntoIterator<Item = Definition>) -> Self {
        Self::default().with(definitions)
    }

    pub(crate) fn with_divs<'n>(mut self, names: impl Iterator<Item = &'n str>) -> Self {
        self.div_matchers = Arc::new(names.map(str::to_owned).collect());
        self
    }

    /// The source name distinguishes a nested claim from an anonymous
    /// div carrying the same class. Only claims require this prepass.
    pub(crate) fn for_claim(
        &self,
        root: V<'_>,
        opener: &dyn Fn(Option<&str>, usize) -> Option<String>,
    ) -> Self {
        let mut scope = self.clone();
        let mut named = HashSet::new();
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            // The authored source contains the include site, never its expansion.
            if kind(node) == NodeKind::Include {
                continue;
            }
            if kind(node) == NodeKind::Div
                && let Some((start, _)) = node.offsets()
                && opener(node.at("pos").at("file").as_str(), start).is_some()
            {
                named.insert(start);
            }
            for_each_slot(node, false, &mut |children, _, _| {
                pending.extend(children.iter());
            });
        }
        scope.named_divs = Some(Arc::new(named));
        scope
    }

    /// The scope of a file that holds `definitions` inside this scope (C2-N-023, C2-N-054).
    /// The first definition of a term wins (C2-B-085), and one in the file wins over this scope.
    pub fn with(&self, definitions: impl IntoIterator<Item = Definition>) -> Self {
        let mut out = self.clone();
        out.occurrence = Arc::default();
        let mut keys = Vec::new();
        let mut terms: Vec<(String, String)> = Vec::new();
        for definition in definitions {
            match definition {
                Definition::Link(key) if !self.link_keys.contains(&key) => keys.push(key),
                Definition::Link(_) => {}
                Definition::Term(term, expansion) => terms.push((term, expansion)),
            }
        }
        if !keys.is_empty() {
            Arc::make_mut(&mut out.link_keys).extend(keys);
        }
        terms.sort_by(|a, b| a.0.cmp(&b.0));
        terms.dedup_by(|later, first| later.0 == first.0);
        // A written chunk holds the definitions of its own document again.
        if !terms.iter().all(|term| holds(&self.abbreviations, term)) {
            terms.extend(self.abbreviations.iter().cloned());
            terms.sort_by(|a, b| a.0.cmp(&b.0));
            terms.dedup_by(|later, first| later.0 == first.0);
            out.abbreviations = Arc::new(terms);
        }
        out
    }

    /// The part of this scope that decides how `root` is written: the terms of
    /// an abbreviation, the keys of a bracket.
    pub fn of_tree(&self, root: V<'_>) -> Self {
        if self.is_empty() {
            return self.clone();
        }
        let (terms, keys) = match root {
            V::Json(value) => json_reads(value),
            _ => view_reads(root),
        };
        self.narrowed(terms, keys)
    }

    /// The part of this scope that decides how `source` is read: the terms that
    /// are words of it, the keys where it holds a bracket.
    pub fn of_text(&self, source: &str) -> Self {
        let terms = !self.abbreviations.is_empty()
            && source
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|word| !word.is_empty() && defines(&self.abbreviations, word));
        self.narrowed(terms, source.contains(ch::LBRACKET))
    }

    fn narrowed(&self, terms: bool, keys: bool) -> Self {
        Self {
            div_matchers: self.div_matchers.clone(),
            named_divs: self.named_divs.clone(),
            occurrence: Arc::clone(&self.occurrence),
            abbreviations: if terms {
                Arc::clone(&self.abbreviations)
            } else {
                Terms::default()
            },
            link_keys: if keys {
                Arc::clone(&self.link_keys)
            } else {
                LinkKeys::default()
            },
        }
    }

    /// The settings of a write inside this scope: its definitions stand in for
    /// those of the document, which a copy per body would make quadratic (carve-rs#4564).
    pub fn settings(&self) -> super::Settings {
        super::Settings {
            scope: (!self.is_empty() || !self.div_matchers.is_empty()).then(|| self.clone()),
            ..super::Settings::default()
        }
    }

    /// [`Self::settings`] for a write of the engine's own claim input.
    pub fn claim_settings(&self) -> super::Settings {
        super::Settings {
            origin: super::Origin::ClaimInput,
            ..self.settings()
        }
    }
}

/// Whether an abbreviation stands below `root`, and whether a bracket does that a link key decides.
fn view_reads(root: V<'_>) -> (bool, bool) {
    let (mut terms, mut keys) = (false, false);
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        match kind(node) {
            NodeKind::Abbreviation => terms = true,
            NodeKind::Text => keys = keys || text(node).contains(ch::LBRACKET),
            NodeKind::Link | NodeKind::Image => keys = keys || has(node, "key"),
            NodeKind::Document => pending.extend(children(node)),
            _ => {}
        }
        if terms && keys {
            break;
        }
        for_each_slot(node, false, &mut |kids, _, _| pending.extend(kids));
    }
    (terms, keys)
}

/// [`view_reads`] in one pass over the objects, without the slot table.
fn json_reads(root: &Value) -> (bool, bool) {
    let (terms, keys) = (Cell::new(false), Cell::new(false));
    json_any(
        root,
        &|(kind, bracket, key): &mut (&str, bool, bool), name, v| match name {
            "type" => *kind = v.as_str().unwrap_or(""),
            "value" => *bracket = v.as_str().is_some_and(|text| text.contains(ch::LBRACKET)),
            "key" => *key = true,
            _ => {}
        },
        &|(kind, bracket, key)| {
            match *kind {
                "abbreviation" => terms.set(true),
                "text" if *bracket => keys.set(true),
                "link" | "image" if *key => keys.set(true),
                _ => {}
            }
            terms.get() && keys.get()
        },
    );
    (terms.get(), keys.get())
}

fn expansion<'t>(terms: &'t [(String, String)], term: &str) -> Option<&'t str> {
    let at = terms
        .binary_search_by(|(known, _)| known.as_str().cmp(term))
        .ok()?;
    terms.get(at).map(|(_, expansion)| expansion.as_str())
}

/// Whether the sorted `terms` hold `term`.
pub(crate) fn defines(terms: &[(String, String)], term: &str) -> bool {
    expansion(terms, term).is_some()
}

fn holds(terms: &[(String, String)], (term, value): &(String, String)) -> bool {
    expansion(terms, term) == Some(value.as_str())
}
