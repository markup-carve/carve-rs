//! C2-A-039, C2-X-032: resolution compares the ids of one view of each extension node, so a
//! claim can end a duplicate id or move it to another list of the node.

use crate::ast::Document;
use crate::diagnostic::Diagnostic;
use crate::resolve::files::Files;
use std::collections::HashMap;

pub(crate) const CODE: &str = "duplicate-id";

/// The authored place of a node with a duplicate id, which its copy in a claim keeps.
#[derive(PartialEq, Eq, Hash)]
struct Site {
    id: String,
    offsets: (usize, usize),
    file: Option<String>,
    include: Vec<(usize, usize)>,
}

/// The duplicate ids of a tree before its claims, by path.
pub(crate) struct Duplicates(HashMap<String, Site>);

/// The path of each duplicate id after the claims, by its path before them.
pub(crate) struct Moved(HashMap<String, Option<String>>);

impl Duplicates {
    pub(crate) fn of(doc: &Document<'_>) -> Self {
        Self(sites(doc).map(|(site, path)| (path, site)).collect())
    }

    /// The duplicates of a tree, none unless `found` reports one.
    pub(crate) fn reported(doc: &Document<'_>, found: &[Diagnostic]) -> Option<Self> {
        found
            .iter()
            .any(|entry| entry.code == CODE)
            .then(|| Self::of(doc))
    }

    pub(crate) fn in_claimed(self, doc: &Document<'_>) -> Moved {
        let mut claimed: HashMap<Site, String> = sites(doc).collect();
        let moved = self.0.into_iter();
        Moved(
            moved
                .map(|(path, site)| (path, claimed.remove(&site)))
                .collect(),
        )
    }
}

impl Moved {
    /// Gives the entry its path in the claimed tree; false where it is no duplicate there.
    pub(crate) fn keep(&self, code: &str, path: &mut Option<String>) -> bool {
        if code != CODE {
            return true;
        }
        match path.as_ref().and_then(|at| self.0.get(at)) {
            Some(Some(now)) => path.clone_from(&Some(now.clone())),
            Some(None) => return false,
            None => {}
        }
        true
    }

    pub(crate) fn apply(&self, found: &mut Vec<Diagnostic>) {
        found.retain_mut(|entry| self.keep(entry.code, &mut entry.path));
    }
}

fn sites(doc: &Document<'_>) -> impl Iterator<Item = (Site, String)> {
    let files = crate::include::has_expanded(doc.children)
        .then(|| Files::build(doc, HashMap::new()));
    let duplicates = crate::resolve::duplicates_of(doc, files.as_ref());
    let mut paths = super::id_paths(doc, &duplicates);
    duplicates.into_iter().filter_map(move |(id, pos, at, _)| {
        let pos = pos?;
        let chain = files.as_ref().map(|files| files.chain_at(at));
        let site = Site {
            id,
            offsets: (pos.start(), pos.end()),
            file: files.as_ref().and_then(|f| f.file_at(at)).map(str::to_string),
            include: chain
                .iter()
                .flatten()
                .map(|site| (site.start_offset, site.end_offset))
                .collect(),
        };
        Some((site, paths.remove(&at)?))
    })
}
