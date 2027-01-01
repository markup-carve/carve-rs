//! C2-W-167: whether the written source gives the extension list of its tree back.

use super::{Tree, WriteOptions, WriterResult};
use crate::api::standard::Standard;
use crate::api::{Carve, ExtensionDeclaration, Input, ParseOptions, WriterExtension, extensions};
use crate::write::lost_declarations::{reportable, written_names};
use std::collections::HashSet;

/// Whether `tree` declares an extension that the source in `written` does not give back.
pub(super) fn is_lost(tree: &Tree, opts: &WriteOptions, written: &WriterResult) -> bool {
    let declared = reportable(tree.document().extensions.as_deref());
    if declared.is_empty() {
        return false;
    }
    let arena = crate::Arena::new();
    let document = tree.document().in_arena(&arena);
    let Claimed {
        declarations: claimed,
        sources,
    } = Claimed::of(&opts.extensions);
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
        let read = read_back(&written.output, &opts.extensions);
        unused.iter().any(|entry| !read.contains(entry))
    }
}

/// What a parse with the extensions of a call declares for the nodes it claims, and the source name of each extension.
#[derive(Default)]
struct Claimed {
    declarations: Vec<ExtensionDeclaration>,
    sources: HashSet<(String, String)>,
}

impl Claimed {
    fn of(names: &[WriterExtension]) -> Self {
        let mut claimed = Self::default();
        for name in names {
            let mut standard = Standard::default();
            if standard.enable(name.as_str(), false).is_ok() {
                for declaration in standard.declarations() {
                    // `carve.tabs` takes the source name `tabs`, as each of these extensions does.
                    let source = declaration.name.rsplit('.').next().unwrap_or_default();
                    let source = source.to_string();
                    claimed.sources.insert((declaration.name.clone(), source));
                    claimed.declarations.push(declaration);
                }
            }
            let Some(bundle) = extensions::standard(name.as_str()) else {
                continue;
            };
            let members = bundle.extensions.into_iter();
            claimed
                .declarations
                .extend(members.map(|member| member.declaration));
            let matchers = bundle.matchers.iter();
            claimed.sources.extend(
                matchers.map(|matcher| (matcher.extension().into(), matcher.name().into())),
            );
        }
        claimed
    }
}

/// The declarations of a parse of `source` with the extensions `names`.
fn read_back(source: &str, names: &[WriterExtension]) -> Vec<ExtensionDeclaration> {
    let mut host = Carve::default();
    for name in names {
        if let WriterExtension::Standard(name) = name
            && host.enable_standard(*name, false).is_err()
        {
            return Vec::new();
        }
    }
    host.parse(Input::Text(source), &ParseOptions::default())
        .ok()
        .and_then(|tree| tree.document().extensions.clone())
        .unwrap_or_default()
}
