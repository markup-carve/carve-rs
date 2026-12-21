//! An include failure has the same source ancestry before and after a claim.
//! A named slot takes precedence over its copy in a fallback.

use crate::ast::{Node, owned};
use crate::diagnostic::Diagnostic;
use std::collections::HashMap;
use std::ops::Range;

type Chain = Vec<Range<usize>>;

#[derive(Default)]
pub(crate) struct IncludePaths {
    paths: HashMap<Chain, (usize, String)>,
    chain: Chain,
    path: String,
}

impl IncludePaths {
    pub(crate) fn for_owned(nodes: &[owned::Node]) -> Self {
        let mut paths = Self::default();
        paths.list(nodes, "children", 0);
        paths
    }

    pub(crate) fn remap(nodes: &[Node<'_>], diagnostics: &mut [Diagnostic]) {
        let paths = std::cell::OnceCell::new();
        for entry in diagnostics {
            let Some(pos) = entry.pos else { continue };
            let Some(path) = entry.path.as_mut() else { continue };
            if !Self::is_failure(entry.code) {
                remap_owner(nodes, path);
                continue;
            }
            let index = paths.get_or_init(|| {
                let mut index = Self::default();
                index.list(nodes, "children", 0);
                index
            });
            let sites = entry.included_by.iter().map(|s| s.start_offset..s.end_offset);
            entry.path = index.lookup(sites, pos.start()..pos.end());
        }
    }

    pub(crate) fn owned_owner(nodes: &[owned::Node], path: &mut String) {
        remap_owner(nodes, path);
    }

    pub(crate) fn is_failure(code: &str) -> bool {
        crate::tables::INCLUDE_CAUSES.iter().any(|(_, cause)| code == *cause)
    }

    pub(crate) fn lookup(&self, sites: impl Iterator<Item=Range<usize>>, own: Range<usize>) -> Option<String> {
        let chain: Chain = sites.chain(std::iter::once(own)).collect();
        self.paths.get(&chain).map(|(_, path)| path.clone())
    }

    fn list<N: Branch>(&mut self, nodes: &[N], field: &str, depth: usize) {
        use std::fmt::Write as _;
        let len = self.path.len();
        for (i, node) in nodes.iter().enumerate() {
            let _ = write!(self.path, "/{field}/{i}");
            let site = node.site();
            if let Some(range) = site.clone() {
                self.chain.push(range);
                if self.paths.get(&self.chain).is_none_or(|(best, _)| depth < *best) {
                    self.paths.insert(self.chain.clone(), (depth, self.path.clone()));
                }
            }
            node.descend(self, depth);
            if site.is_some() {
                self.chain.pop();
            }
            self.path.truncate(len);
        }
    }

    fn slot<N: Branch>(&mut self, name: &str, nodes: &[N], depth: usize) {
        let escaped = name.replace('~', "~0").replace('/', "~1");
        self.list(nodes, &format!("slots/{escaped}"), depth);
    }
}

/// A div claim moves its children into a named slot without changing
/// their order. Preserve the suffix of paths into inline or table fields.
fn remap_owner<N: Branch>(mut nodes: &[N], path: &mut String) {
    use std::fmt::Write as _;
    let mut rest = path.as_str();
    let mut field = "children";
    let mut mapped = String::new();
    while let Some(tail) = rest.strip_prefix("/children/") {
        let index = tail.split('/').next().unwrap_or_default();
        let Some(node) = index.parse().ok().and_then(|i: usize| nodes.get(i)) else { break };
        let _ = write!(mapped, "/{field}/{index}");
        rest = &tail[index.len()..];
        (field, nodes) = node.body();
    }
    mapped.push_str(rest);
    *path = mapped;
}

trait Branch: Sized {
    fn body(&self) -> (&'static str, &[Self]);
    fn site(&self) -> Option<Range<usize>>;
    fn descend(&self, paths: &mut IncludePaths, depth: usize);
}

impl Branch for Node<'_> {
    fn body(&self) -> (&'static str, &[Self]) {
        if let Self::BlockExtension(ext) = self {
            for (name, field) in [("body", "slots/body"), ("tabs", "slots/tabs")] {
                if let Some(nodes) = crate::ast::extension::slot(ext.slots.as_deref().unwrap_or_default(), name) {
                    return (field, nodes);
                }
            }
        }
        ("children", self.children().unwrap_or_default())
    }

    fn site(&self) -> Option<Range<usize>> {
        let Self::Include(include) = self else { return None };
        let pos = include.pos?;
        Some(pos.start()..pos.end())
    }

    fn descend(&self, paths: &mut IncludePaths, depth: usize) {
        if let Some(children) = self.children() {
            paths.list(children, "children", depth);
        }
        if let Self::BlockExtension(ext) = self {
            paths.list(ext.fallback, "fallback", depth + 1);
            for slot in ext.slots.as_deref().into_iter().flatten() {
                paths.slot(slot.name, slot.nodes, depth);
            }
        }
    }
}

impl Branch for owned::Node {
    fn body(&self) -> (&'static str, &[Self]) {
        if let Self::BlockExtension(ext) = self {
            for (name, field) in [("body", "slots/body"), ("tabs", "slots/tabs")] {
                if let Some(nodes) = ext.slot(name).map(owned::Children::as_slice) {
                    return (field, nodes);
                }
            }
        }
        ("children", self.children().map(owned::Children::as_slice).unwrap_or_default())
    }

    fn site(&self) -> Option<Range<usize>> {
        let Self::Include(include) = self else { return None };
        let pos = include.pos.as_ref()?;
        Some(pos.start()..pos.end())
    }

    fn descend(&self, paths: &mut IncludePaths, depth: usize) {
        if let Some(children) = self.children() {
            paths.list(children.as_slice(), "children", depth);
        }
        if let Self::BlockExtension(ext) = self {
            paths.list(ext.fallback.as_slice(), "fallback", depth + 1);
            for slot in ext.slots.iter().flatten() {
                paths.slot(slot.name(), slot.nodes.as_slice(), depth);
            }
        }
    }
}
