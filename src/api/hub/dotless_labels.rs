//! A label folds by lower and then upper case, as carve-js folds it, so a dotless i is an i. comrak keeps the two
//! apart and leaves such a reference unresolved.

use super::super::gfm;
use super::markdown::plain_options;
use comrak::ResolvedReference;
use comrak::nodes::NodeValue;
use comrak::options::{BrokenLinkCallback, BrokenLinkReference};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

/// comrak's own floor for the text that references may expand to.
const EXPANSION_FLOOR: usize = 100_000;

/// The import reads a document several times with one resolver.
const READS: usize = 8;

struct Resolver {
    input: String,
    gfm: bool,
    definitions: OnceLock<HashMap<String, ResolvedReference>>,
    remaining: AtomicUsize,
}

/// Resolves the references of `input` that differ from their definition in a dotless i.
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

impl BrokenLinkCallback for Resolver {
    fn resolve(&self, link: BrokenLinkReference<'_>) -> Option<ResolvedReference> {
        let key = gfm::label_key(link.original);
        // A dotless i folds to an i, so no other label can meet one.
        if !key.contains('i') {
            return None;
        }
        let found = self.definitions.get_or_init(|| self.read()).get(&key)?;
        let size = found.url.len() + found.title.len();
        self.remaining
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(size)
            })
            .ok()?;
        Some(found.clone())
    }
}

impl Resolver {
    fn read(&self) -> HashMap<String, ResolvedReference> {
        let arena = comrak::Arena::new();
        let options = plain_options(&self.input, self.gfm);
        let root = comrak::parse_document(&arena, &self.input, &options);
        gfm::collect(root, None, &self.input, &[], self.gfm, None)
            .labeled_sources()
            .filter_map(|(key, source)| Some((key, destination(source)?)))
            .collect()
    }
}

/// The destination and title of one definition, as comrak reads them.
fn destination(source: &str) -> Option<ResolvedReference> {
    let label = source.get(..=gfm::closing_bracket(source)?)?;
    let arena = comrak::Arena::new();
    let probe = format!("{source}\n\n{label}");
    let root = comrak::parse_document(&arena, &probe, &comrak::Options::default());
    root.descendants()
        .find_map(|node| match &node.data.borrow().value {
            NodeValue::Link(link) => {
                Some(ResolvedReference::new(link.url.clone(), link.title.clone()))
            }
            _ => None,
        })
}
