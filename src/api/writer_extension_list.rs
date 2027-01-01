//! C2-W-167: whether the written source gives the extension list of its tree back.

use super::{Tree, WriteOptions, WriterResult};
use crate::api::{
    Carve, ExtensionDeclaration, Input, ParseOptions, StandardExtension, WriterExtension,
    extensions,
};
use crate::write::lost_declarations::{reportable, written_names};
use std::collections::HashSet;
use std::sync::Arc;

/// The host of a write. Only a copy of it reads, so a panic leaves nothing half changed.
#[derive(Debug, Clone)]
pub(crate) struct Host(Arc<Carve>);

impl std::panic::UnwindSafe for Host {}
impl std::panic::RefUnwindSafe for Host {}

impl Host {
    pub(crate) fn of(host: &Carve) -> Self {
        Self(Arc::new(host.clone()))
    }
}

/// Whether `tree` declares an extension that the source in `written` does not give back.
pub(super) fn is_lost(tree: &Tree, opts: &WriteOptions, written: &WriterResult) -> bool {
    let declared = reportable(tree.document().extensions.as_deref());
    if declared.is_empty() {
        return false;
    }
    let arena = crate::Arena::new();
    let document = tree.document().in_arena(&arena);
    let reader = reader(opts);
    let Claimed {
        declarations: claimed,
        sources,
    } = Claimed::of(&reader);
    // A reader with the extensions of the call makes no node from a source name that their matchers do not take.
    let gives = |name: &str, source: &str| {
        !claimed.iter().any(|own| own.name == name)
            || sources.contains(&(name.to_string(), source.to_string()))
    };
    let document = crate::view::V::Doc(&document);
    let names = written_names(document, &written.diagnostics, gives);
    let (used, unused): (Vec<_>, Vec<_>) = declared
        .into_iter()
        .partition(|entry| names.contains(&entry.name));
    // A reader with the extensions of the call declares its own entry; only another reader could declare a foreign one.
    let is_changed = |entry: &ExtensionDeclaration| {
        let own = claimed.iter().find(|own| own.name == entry.name);
        own.is_some_and(|own| own != entry)
    };
    if used.into_iter().any(is_changed) || unused.iter().any(|entry| !claimed.contains(entry)) {
        return true;
    }
    // The source can hold a form that a matcher claims although the tree holds no node of the extension.
    !unused.is_empty() && {
        let read = read_back(&written.output, &reader);
        unused.iter().any(|entry| !read.contains(entry))
    }
}

/// The host that reads with the extensions of the call: the one that writes, and the extensions of `opts`.
fn reader(opts: &WriteOptions) -> Carve {
    let mut host = opts
        .host
        .as_ref()
        .map_or_else(Carve::new, |host| (*host.0).clone());
    for name in &opts.extensions {
        if let WriterExtension::Standard(name) = name {
            claim_standard(&mut host, *name);
        }
    }
    host
}

/// Gives `host` the matchers of the standard extension `name`, also where it has registered the extension without one.
fn claim_standard(host: &mut Carve, name: StandardExtension) {
    let Some(bundle) = extensions::standard(name.as_str()) else {
        // Each of these is a switch of the host, which no registration refuses.
        let _ = host.enable_standard(name, false);
        return;
    };
    let claims = |host: &Carve, name: &str| host.matchers.iter().any(|m| m.extension() == name);
    let missing: HashSet<String> = bundle
        .extensions
        .iter()
        .map(|member| member.declaration.name.clone())
        .filter(|name| !claims(host, name))
        .collect();
    for member in bundle.extensions {
        if missing.contains(&member.declaration.name) {
            host.extensions.put(member);
        }
    }
    for matcher in bundle.matchers {
        // A matcher of the host for the same source name reads first (C2-X-014).
        if missing.contains(matcher.extension()) && host.matchers.check(&matcher).is_ok() {
            host.matchers.push(matcher);
        }
    }
}

/// What a parse with a host declares for the nodes it claims, and the source names of each extension.
#[derive(Default)]
struct Claimed {
    declarations: Vec<ExtensionDeclaration>,
    sources: HashSet<(String, String)>,
}

impl Claimed {
    fn of(host: &Carve) -> Self {
        let mut claimed = Self::default();
        for declaration in host.standard.declarations() {
            // `carve.tabs` takes the source name `tabs`, as each of these extensions does.
            let source = declaration.name.rsplit('.').next().unwrap_or_default();
            let source = source.to_string();
            claimed.sources.insert((declaration.name.clone(), source));
            claimed.declarations.push(declaration);
        }
        for matcher in host.matchers.iter() {
            let pair = (matcher.extension().to_string(), matcher.name().to_string());
            let declaration = host.extensions.declaration(&pair.0);
            claimed.declarations.extend(declaration);
            claimed.sources.insert(pair);
        }
        claimed
    }
}

/// The declarations of a parse of `source` with `host`.
fn read_back(source: &str, host: &Carve) -> Vec<ExtensionDeclaration> {
    host.parse(Input::Text(source), &ParseOptions::default())
        .ok()
        .and_then(|tree| tree.document().extensions.clone())
        .unwrap_or_default()
}
