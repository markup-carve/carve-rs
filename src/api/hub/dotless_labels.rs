//! A label folds by lower and then upper case, as carve-js folds it, so a dotless i is an i. comrak keeps the two
//! apart and leaves such a reference unresolved.

use super::super::gfm::label_key;
use super::markdown::plain_options;
use comrak::ResolvedReference;
use comrak::nodes::{AstNode, NodeValue};
use comrak::options::{BrokenLinkCallback, BrokenLinkReference};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};

/// comrak's own floor for the text that references may expand to.
const EXPANSION_FLOOR: usize = 100_000;

/// The import reads a document several times with one resolver.
const READS: usize = 8;

static LABEL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\[((?:\\[\s\S]|[^\\\[\]])+)\]:").ok());

struct Resolver {
    input: String,
    gfm: bool,
    definitions: OnceLock<HashMap<String, ResolvedReference>>,
    remaining: AtomicUsize,
}

/// Resolves the references of `input` that differ from their definition in a dotless i. `input` is the text comrak
/// parses, since a reread respells labels.
pub(super) fn resolver(input: &str, gfm: bool) -> Option<Arc<dyn BrokenLinkCallback>> {
    (input.contains('ı') && input.contains("]:")).then(|| {
        Arc::new(Resolver {
            input: input.to_owned(),
            gfm,
            definitions: OnceLock::new(),
            remaining: AtomicUsize::new(input.len().max(EXPANSION_FLOOR).saturating_mul(READS)),
        }) as Arc<dyn BrokenLinkCallback>
    })
}

/// `options` for a parse of `text`, a respelled reading of the input they were made for.
pub(super) fn for_reading<'o>(
    text: &str,
    options: &comrak::Options<'o>,
    gfm: bool,
) -> Option<comrak::Options<'o>> {
    options.parse.broken_link_callback.as_ref()?;
    let mut options = options.clone();
    options.parse.broken_link_callback = resolver(text, gfm);
    Some(options)
}

impl BrokenLinkCallback for Resolver {
    fn resolve(&self, link: BrokenLinkReference<'_>) -> Option<ResolvedReference> {
        let key = label_key(link.original);
        // A dotless i folds to an i, so no other label can meet one.
        if !key.contains('i') {
            return None;
        }
        let found = self.definitions.get_or_init(|| self.read()).get(&key)?;
        let size = found.url.len() + found.title.len();
        let mut left = self.remaining.load(Ordering::Relaxed);
        while let Err(now) = self.remaining.compare_exchange_weak(
            left,
            left.checked_sub(size)?,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            left = now;
        }
        Some(found.clone())
    }
}

impl Resolver {
    /// Whether a definition-shaped label is one, and where it points, is comrak's answer: a shortcut reference to
    /// each stands in a paragraph of its own in front of the input.
    fn read(&self) -> HashMap<String, ResolvedReference> {
        let mut seen = HashSet::new();
        let labels: Vec<String> = LABEL
            .as_ref()
            .into_iter()
            .flat_map(|label| label.captures_iter(&self.input))
            .filter_map(|found| Some(one_line(found.get(1)?.as_str())))
            .filter(|label| !label.starts_with('^') && label_key(label).contains('i'))
            .filter(|label| seen.insert(label.clone()))
            .collect();
        let mut probe = String::with_capacity(self.input.len() * 2);
        for label in &labels {
            probe.extend(["[", label, "]\n\n"]);
        }
        probe.push_str(&self.input);
        let arena = comrak::Arena::new();
        let root = comrak::parse_document(&arena, &probe, &plain_options(&self.input, self.gfm));
        let mut definitions = HashMap::new();
        for (label, paragraph) in labels.iter().zip(root.children()) {
            if let Some(found) = only_link(paragraph) {
                definitions.entry(label_key(label)).or_insert(found);
            }
        }
        definitions
    }
}

/// A label over several lines, without the quote markers in front of them.
fn one_line(label: &str) -> String {
    let mut lines = label.split(['\n', '\r']);
    let mut out = lines.next().unwrap_or_default().trim().to_owned();
    for line in lines {
        let line = line.trim_start_matches(['>', ' ', '\t']).trim_end();
        if !line.is_empty() {
            out.push(' ');
            out.push_str(line);
        }
    }
    out
}

fn only_link<'a>(paragraph: &'a AstNode<'a>) -> Option<ResolvedReference> {
    let child = paragraph.first_child()?;
    if child.next_sibling().is_some() {
        return None;
    }
    match &child.data.borrow().value {
        NodeValue::Link(link) => Some(ResolvedReference::new(link.url.clone(), link.title.clone())),
        _ => None,
    }
}
