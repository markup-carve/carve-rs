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
fn remap_owner<N: Branch>(nodes: &[N], path: &mut String) {
    use std::fmt::Write as _;
    let mut rest = path.as_str();
    let mut parent: Option<&N> = None;
    let mut mapped = String::new();
    let mut fallback = None;
    while let Some(tail) = rest.strip_prefix("/children/") {
        let key = tail.split('/').next().unwrap_or_default();
        let Ok(at) = key.parse::<usize>() else { break };
        let next = match parent {
            None => nodes.get(at).map(|node| ("children", at, node)),
            Some(node) => node.child(at),
        };
        let Some((field, index, node)) = next else {
            if let Some((length, index, suffix)) = fallback {
                mapped.truncate(length);
                let _ = write!(mapped, "/fallback/{index}{suffix}");
                rest = "";
            }
            break;
        };
        if let Some(current) = parent && let Some(offset) = current.body_offset() {
            fallback = Some((mapped.len(), offset + at, &tail[key.len()..]));
        }
        let _ = write!(mapped, "/{field}/{index}");
        rest = &tail[key.len()..];
        parent = Some(node);
    }
    append_tail(parent, rest, &mut mapped);
    *path = mapped;
}

fn append_tail<N: Branch>(parent: Option<&N>, mut rest: &str, mapped: &mut String) {
    if let Some(node) = parent {
        if let Some(title) = rest.strip_prefix("/title/") && node.slot("caption").is_some() {
            mapped.push_str("/slots/caption/");
            rest = title;
        } else if rest.starts_with("/title/") && node.slot("title").is_some() {
            mapped.push_str("/slots");
        } else if (rest.starts_with("/caption") || rest.starts_with("/title/")) && node.fenced() {
            mapped.push_str("/fallback/0");
        }
    }
    mapped.push_str(rest);
}

trait Branch: Sized {
    fn slot(&self, name: &str) -> Option<&[Self]>;
    fn fenced(&self) -> bool;
    fn body_offset(&self) -> Option<usize>;
    fn child(&self, at: usize) -> Option<(&'static str, usize, &Self)>;
    fn site(&self) -> Option<Range<usize>>;
    fn descend(&self, paths: &mut IncludePaths, depth: usize);
}

impl Branch for Node<'_> {
    fn slot(&self, name: &str) -> Option<&[Self]> {
        let Self::BlockExtension(ext) = self else { return None };
        crate::ast::extension::slot(ext.slots.as_deref()?, name)
    }

    fn body_offset(&self) -> Option<usize> {
        let Self::BlockExtension(ext) = self else { return None };
        ext.fallback.len().checked_sub(self.slot("body")?.len())
    }

    fn fenced(&self) -> bool {
        matches!(self, Self::BlockExtension(ext) if matches!(ext.fallback.first(), Some(Self::CodeBlock(_))))
    }

    fn child(&self, at: usize) -> Option<(&'static str, usize, &Self)> {
        if let Self::BlockExtension(ext) = self {
            for (name, field) in [("body", "slots/body"), ("tabs", "slots/tabs"), ("rows", "slots/rows")] {
                if let Some(nodes) = self.slot(name) {
                    return Some((field, at, nodes.get(at)?));
                }
            }
            if let Some(panels) = self.slot("panels") {
                let body = &*ext.fallback;
                if let Some(comment @ Self::Comment(_)) = body.get(at) {
                    return Some(("fallback", at, comment));
                }
                let start = |n: &Self| n.pos().map(crate::ast::Pos::start);
                let index = panels.binary_search_by_key(&start(body.get(at)?), start).ok()?;
                return Some(("slots/panels", index, panels.get(index)?));
            }
        }
        Some(("children", at, self.children()?.get(at)?))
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
    fn slot(&self, name: &str) -> Option<&[Self]> {
        let Self::BlockExtension(ext) = self else { return None };
        ext.slot(name).map(owned::Children::as_slice)
    }

    fn body_offset(&self) -> Option<usize> {
        let Self::BlockExtension(ext) = self else { return None };
        ext.fallback.len().checked_sub(self.slot("body")?.len())
    }

    fn fenced(&self) -> bool {
        matches!(self, Self::BlockExtension(ext) if matches!(ext.fallback.first(), Some(Self::CodeBlock(_))))
    }

    fn child(&self, at: usize) -> Option<(&'static str, usize, &Self)> {
        if let Self::BlockExtension(ext) = self {
            for (name, field) in [("body", "slots/body"), ("tabs", "slots/tabs"), ("rows", "slots/rows")] {
                if let Some(nodes) = self.slot(name) {
                    return Some((field, at, nodes.get(at)?));
                }
            }
            if let Some(panels) = self.slot("panels") {
                let body = ext.fallback.as_slice();
                if let Some(comment @ Self::Comment(_)) = body.get(at) {
                    return Some(("fallback", at, comment));
                }
                let start = |n: &Self| n.pos().as_ref().map(|pos| pos.start());
                let index = panels.binary_search_by_key(&start(body.get(at)?), start).ok()?;
                return Some(("slots/panels", index, panels.get(index)?));
            }
        }
        Some(("children", at, self.children()?.get(at)?))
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
