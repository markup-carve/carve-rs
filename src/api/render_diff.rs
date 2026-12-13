//! Readable HTML changes between two trees (C2-H-219 to C2-H-222).
// Alignment indices are bounded by their slice lengths, and the remaining
// expectations are for fixed regexes and Step variants constructed here.
#![allow(clippy::indexing_slicing, clippy::expect_used)]

mod blocks;
mod compare;
mod fragment_context;
mod identity;
mod items;
mod layout;
mod lcs;
mod profile;
mod resolution;

use compare::Authored;
use compare::{Source, compatible, equal, results_differ};
use fragment_context::FragmentContext;
use identity::stable_fragment_positions;
use layout::indent_html;

use super::{Carve, Error, RenderOptions, Tree};
use finl_unicode::categories::{CharacterCategories, MajorCategory};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;

const OPEN_INS: &str = "<ins class=\"carve-diff\">";
const OPEN_DEL: &str = "<del class=\"carve-diff\">";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Same,
    Pair,
    Old,
    New,
}

#[derive(Clone, Copy)]
struct Step<'a> {
    kind: Kind,
    old: Option<&'a Value>,
    next: Option<&'a Value>,
}

struct Diff<'a> {
    host: &'a Carve,
    fragment_host: Option<Carve>,
    old: &'a Value,
    next: &'a Value,
    /// Definitions each fragment may read, with notes selected by its references.
    old_base: FragmentContext,
    next_base: FragmentContext,
    opts: &'a RenderOptions,
    live_opts: &'a RenderOptions,
    old_tasks: profile::OldTasks,
    /// The whole-tree resolution the fragments of each side read.
    old_facts: Option<std::rc::Rc<crate::resolve::fragment::Facts>>,
    next_facts: Option<std::rc::Rc<crate::resolve::fragment::Facts>>,
    old_internal_positions: bool,
    next_internal_positions: bool,
    /// Blocks inside a container: headings there render without a section wrapper.
    nested: std::cell::Cell<usize>,
    /// The definitions that differ, whose anchored uses may render differently.
    changed: compare::ChangedDefinitions,
}

/// Renders the change from `before` to `after` as a safe HTML fragment.
/// The trees are left unchanged and ordinary render options apply.
///
/// # Errors
///
/// Returns the same render or tree errors as [`super::render_tree`].
pub fn render_diff(before: &Tree, after: &Tree, opts: &RenderOptions) -> Result<String, Error> {
    Carve::new().render_diff(before, after, opts)
}

impl Carve {
    /// A readable HTML diff with this host's registered renderers.
    ///
    /// # Errors
    ///
    /// Returns the same render or tree errors as [`Self::render_tree`].
    pub fn render_diff(
        &self,
        before: &Tree,
        after: &Tree,
        opts: &RenderOptions,
    ) -> Result<String, Error> {
        let before_view = self.transformed_view(before, opts)?;
        let after_view = self.transformed_view(after, opts)?;
        let before_view = match before_view {
            Some(view) => view,
            None => expanded(before, opts)?,
        };
        let after_view = match after_view {
            Some(view) => view,
            None => expanded(after, opts)?,
        };
        let (before_tree, old_internal_positions) = stable_fragment_positions(before_view);
        let (after_tree, next_internal_positions) = stable_fragment_positions(after_view);
        let mut old = super::deep_json(&super::encode_tree(&before_tree))
            .map_err(|e| Error::option("before", e.to_string()))?;
        let mut next = super::deep_json(&super::encode_tree(&after_tree))
            .map_err(|e| Error::option("after", e.to_string()))?;
        if equal(&old, &next) {
            return self.render_tree(after, opts);
        }
        let with_notes = children(&old)
            .iter()
            .chain(children(&next))
            .any(|n| kind(n) == "footnote");
        let fragment_host = self.extensions.has_transforms().then(|| {
            let mut host = self.clone();
            host.diff_transformed_view = true;
            host
        });
        let mut compared_opts = opts.clone();
        if fragment_host.is_some() {
            compared_opts.heading_shift = 0;
        }
        // C2-H-096: fragments resolve against the authored trees, as the profile degrades after resolution.
        let old_facts =
            crate::resolve::fragment::Facts::scope(None, old_internal_positions, || {
                fragment_host
                    .as_ref()
                    .unwrap_or(self)
                    .fragment_facts(&before_tree, &compared_opts)
            });
        let next_facts =
            crate::resolve::fragment::Facts::scope(None, next_internal_positions, || {
                fragment_host
                    .as_ref()
                    .unwrap_or(self)
                    .fragment_facts(&after_tree, &compared_opts)
            });
        // The degraded blocks still resolve against the authored definitions, which the profile drops.
        let old_base = fragment_base(&old);
        let next_base = fragment_base(&next);
        // C2-H-219: the blocks are compared in the form the profile writes them (C2-H-165).
        let labels =
            self.degrade_profile_blocks(&mut next, after, &compared_opts, next_internal_positions)?;
        let old_labels =
            self.degrade_profile_blocks(&mut old, before, &compared_opts, old_internal_positions)?;
        let diff = Diff {
            host: self,
            fragment_host,
            old: &old,
            next: &next,
            changed: compare::ChangedDefinitions::between(&old_base, &next_base),
            old_base: FragmentContext::new(old_base),
            next_base: FragmentContext::new(next_base),
            opts: &compared_opts,
            live_opts: opts,
            old_tasks: profile::OldTasks::new(old_labels, &old),
            old_facts,
            next_facts,
            old_internal_positions,
            next_internal_positions,
            nested: std::cell::Cell::new(0),
        };
        let a = children(&old);
        let b = children(&next);
        let body = diff.document(a, b)?;
        let notes = if with_notes {
            diff.notes(before, after)?
        } else {
            String::new()
        };
        let html = [body, notes]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let html = reconcile_live(&html, &self.render_tree(after, opts)?);
        Ok(labels.restore(html))
    }
}

/// The tree a render shows: its snippet uses expanded, as in carve-js `resolveDiffView`.
fn expanded(tree: &Tree, opts: &RenderOptions) -> Result<Tree, Error> {
    Tree::from_owned(
        crate::expanded_owned(tree.document(), opts),
        tree.top.clone(),
    )
}

/// The document fields and definitions a single-block fragment keeps.
fn fragment_base(doc: &Value) -> Value {
    let mut base = serde_json::Map::new();
    if let Some(map) = doc.as_object() {
        for (key, value) in map {
            if key != "children" {
                base.insert(key.clone(), value.clone());
            }
        }
    }
    let definitions: Vec<_> = children(doc)
        .iter()
        .filter(|n| {
            matches!(
                kind(n),
                "link_reference_definition"
                    | "footnote"
                    | "citation_definition"
                    | "abbreviation_def"
            )
        })
        .cloned()
        .collect();
    base.insert("children".into(), definitions.into());
    base.into()
}

fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(|value| value.as_array())
        .map_or(&[], Vec::as_slice)
}

fn kind(node: &Value) -> &str {
    node.get("type")
        .and_then(|value| value.as_str())
        .unwrap_or("")
}

/// Pairs within one gap; `None` pairs nothing, so all deletions come before all insertions.
type CanPair = Option<fn(&Value, &Value) -> bool>;

fn gap<'a>(old: &'a [Value], next: &'a [Value], can_pair: CanPair) -> Vec<Step<'a>> {
    let mut out = Vec::new();
    let mut search = 0;
    for a in old {
        let found =
            can_pair.and_then(|can_pair| (search..next.len()).find(|&j| can_pair(a, &next[j])));
        if let Some(j) = found {
            for b in &next[search..j] {
                out.push(Step {
                    kind: Kind::New,
                    old: None,
                    next: Some(b),
                });
            }
            out.push(Step {
                kind: Kind::Pair,
                old: Some(a),
                next: Some(&next[j]),
            });
            search = j + 1;
        } else {
            out.push(Step {
                kind: Kind::Old,
                old: Some(a),
                next: None,
            });
        }
    }
    for b in &next[search..] {
        out.push(Step {
            kind: Kind::New,
            old: None,
            next: Some(b),
        });
    }
    out
}

fn align<'a>(old: &'a [Value], next: &'a [Value], can_pair: CanPair) -> Vec<Step<'a>> {
    let old_keys = old.iter().map(Authored).collect::<Vec<_>>();
    let next_keys = next.iter().map(Authored).collect::<Vec<_>>();
    let found = if old.len().saturating_mul(next.len()) <= 4_096
        || lcs::middle_pairs(&old_keys, &next_keys) <= 4_096
    {
        lcs::align(&old_keys, &next_keys)
    } else {
        let old_hashes = old
            .iter()
            .map(compare::authored_fingerprint)
            .collect::<Vec<_>>();
        let next_hashes = next
            .iter()
            .map(compare::authored_fingerprint)
            .collect::<Vec<_>>();
        lcs::align_unique(&old_keys, &next_keys, &old_hashes, &next_hashes)
            .unwrap_or_else(|| lcs::align(&old_keys, &next_keys))
    };
    let can_pair = can_pair.filter(|_| found.aligned);
    let mut out = Vec::new();
    let (mut oi, mut ni) = (0, 0);
    for (o, n) in found.anchors {
        out.extend(gap(&old[oi..o], &next[ni..n], can_pair));
        out.push(Step {
            kind: Kind::Same,
            old: Some(&old[o]),
            next: Some(&next[n]),
        });
        oi = o + 1;
        ni = n + 1;
    }
    out.extend(gap(&old[oi..], &next[ni..], can_pair));
    out
}

fn inside(html: &str) -> &str {
    let Some(start) = html.find('>') else {
        return html;
    };
    let Some(end) = html.rfind("</") else {
        return html;
    };
    if end <= start {
        html
    } else {
        &html[start + 1..end]
    }
}

fn with_inside(html: &str, body: &str) -> String {
    let Some(start) = html.find('>') else {
        return html.to_string();
    };
    let Some(end) = html.rfind("</") else {
        return html.to_string();
    };
    if end <= start {
        return html.to_string();
    }
    format!("{}{}{}", &html[..start + 1], body, &html[end..])
}

fn replace_text_element(html: &str, body: &str) -> String {
    let re = regex::Regex::new(r"<(p|h[1-6]|li|dt|dd)\b[^>]*>").expect("fixed regex");
    let Some(found) = re.captures(html) else {
        return with_inside(html, body);
    };
    let tag = found.get(1).expect("tag").as_str();
    let open = found.get(0).expect("open");
    let start = open.end();
    let Some(close) = html[start..].find(&format!("</{tag}>")) else {
        return html.to_string();
    };
    format!("{}{}{}", &html[..start], body, &html[start + close..])
}

fn quote_body(html: &str, body: &str) -> String {
    let Some(open_start) = html.find("<blockquote") else {
        return html.to_string();
    };
    let Some(open_end) = html[open_start..].find('>').map(|at| open_start + at + 1) else {
        return html.to_string();
    };
    let Some(close) = html.rfind("</blockquote>") else {
        return html.to_string();
    };
    let prefix = &html[..open_start];
    let column = prefix.len() - prefix.trim_end_matches(' ').len();
    let level = if prefix.len() == column || prefix[..prefix.len() - column].ends_with('\n') {
        column / 2
    } else {
        0
    };
    if body.is_empty() {
        return format!("{}\n{}", &html[..open_end], &html[close..]);
    }
    format!(
        "{}\n{}\n{}{}",
        &html[..open_end],
        indent_html(body, i32::try_from(level + 1).unwrap_or(1)),
        "  ".repeat(level),
        &html[close..]
    )
}

fn captioned_quote(html: &str) -> String {
    html.replace("  <blockquote><p>", "  <blockquote>\n    <p>")
        .replace("</p></blockquote>", "</p>\n  </blockquote>")
}

fn depth(levels: usize) -> i32 {
    i32::try_from(levels).unwrap_or(i32::MAX)
}

fn heading_section(html: &str) -> Option<(String, String)> {
    let first = html.find('\n')?;
    let last = html.rfind('\n')?;
    if last <= first || !html.ends_with("</section>") {
        return None;
    }
    let body = indent_html(&html[first + 1..last], -1);
    Some((html[..first].to_string(), body))
}

fn note_section(html: &str) -> String {
    let Some(start) = html.find("<section role=\"doc-endnotes\"") else {
        return String::new();
    };
    let re = regex::Regex::new(r"</?section\b[^>]*>").expect("fixed section regex");
    let mut depth = 0i32;
    for tag in re.find_iter(&html[start..]) {
        depth += if tag.as_str().starts_with("</") {
            -1
        } else {
            1
        };
        if depth == 0 {
            return html[start..start + tag.end()].to_string();
        }
    }
    String::new()
}

fn tag_end(html: &str, start: usize) -> Option<usize> {
    let mut quote = None;
    for (offset, ch) in html[start..].char_indices() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(ch),
            (None, '>') => return Some(start + offset + 1),
            _ => {}
        }
    }
    None
}

fn map_live_tags(html: &str, mut visit: impl FnMut(&str) -> String) -> String {
    let re = regex::Regex::new(r"</?[A-Za-z]").expect("fixed tag regex");
    let mut out = String::new();
    let mut last = 0;
    let mut hidden: Vec<bool> = Vec::new();
    for found in re.find_iter(html) {
        if found.start() < last {
            continue;
        }
        let Some(end) = tag_end(html, found.start()) else {
            break;
        };
        out.push_str(&html[last..found.start()]);
        let tag = &html[found.start()..end];
        if tag.starts_with("</del") {
            hidden.pop();
            out.push_str(tag);
        } else if tag.starts_with("<del") {
            let behind = hidden.last().copied().unwrap_or(false);
            hidden.push(behind || tag.contains("class=\"carve-diff\""));
            out.push_str(tag);
        } else if hidden.last() == Some(&true) {
            out.push_str(tag);
        } else {
            out.push_str(&visit(tag));
        }
        last = end;
    }
    out.push_str(&html[last..]);
    out
}

fn identity_pattern() -> regex::Regex {
    regex::Regex::new(r#"(?i)(\s)(id|name|href|for|aria-labelledby|aria-describedby|aria-controls|aria-owns|headers)=(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#)
        .expect("fixed identity regex")
}

fn identity_values(html: &str, re: &regex::Regex) -> HashMap<String, Vec<String>> {
    let mut values: HashMap<String, Vec<String>> = HashMap::new();
    map_live_tags(html, |tag| {
        for caps in re.captures_iter(tag) {
            let key = caps[2].to_ascii_lowercase();
            let value = caps
                .get(3)
                .or_else(|| caps.get(4))
                .or_else(|| caps.get(5))
                .map_or("", |m| m.as_str());
            values.entry(key).or_default().push(value.to_string());
        }
        tag.to_string()
    });
    values
}

fn reconcile_live(html: &str, canonical: &str) -> String {
    let re = identity_pattern();
    let expected = identity_values(canonical, &re);
    let actual = identity_values(html, &re);
    let mut seen: HashMap<String, usize> = HashMap::new();
    let adjusted = map_live_tags(html, |tag| {
        re.replace_all(tag, |caps: &regex::Captures<'_>| {
            let key = caps[2].to_ascii_lowercase();
            let at = seen.entry(key.clone()).or_default();
            let current = *at;
            *at += 1;
            let Some(values) = expected
                .get(&key)
                .filter(|e| actual.get(&key).is_some_and(|a| a.len() == e.len()))
            else {
                return caps[0].to_string();
            };
            let quote = if caps.get(3).is_some() {
                "\""
            } else if caps.get(4).is_some() {
                "'"
            } else {
                ""
            };
            format!("{}{}={quote}{}{quote}", &caps[1], &caps[2], values[current])
        })
        .into_owned()
    });
    reconcile_note_labels(&adjusted, canonical)
}

fn reconcile_note_labels(html: &str, canonical: &str) -> String {
    let re = regex::Regex::new(
        r#"(?s)<a\b[^>]*id="([^"]+)"[^>]*role="doc-noteref"[^>]*><sup>(.*?)</sup></a>"#,
    )
    .expect("fixed note reference regex");
    let labels = re
        .captures_iter(canonical)
        .map(|c| (c[1].to_string(), c[2].to_string()))
        .collect::<HashMap<_, _>>();
    re.replace_all(html, |caps: &regex::Captures<'_>| {
        let Some(label) = labels.get(&caps[1]) else {
            return caps[0].to_string();
        };
        caps[0].replacen(
            &format!("<sup>{}</sup>", &caps[2]),
            &format!("<sup>{label}</sup>"),
            1,
        )
    })
    .into_owned()
}

fn mark_cell(html: &str, kind: Kind) -> String {
    let body = inside(html);
    let marked = if body.is_empty() {
        if kind == Kind::Old {
            format!("{OPEN_DEL}</del>")
        } else {
            format!("{OPEN_INS}</ins>")
        }
    } else {
        marker(kind, body)
    };
    with_inside(html, &marked)
}

fn mark_row(html: &str, kind: Kind) -> String {
    let re = regex::Regex::new(r"(?s)<t[dh][^>]*>.*?</t[dh]>").expect("fixed regex");
    re.replace_all(html, |caps: &regex::Captures<'_>| mark_cell(&caps[0], kind))
        .into_owned()
}

fn marker(kind: Kind, html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    let (open, close) = if kind == Kind::Old {
        (OPEN_DEL, "</del>")
    } else {
        (OPEN_INS, "</ins>")
    };
    format!("{open}{html}{close}")
}

fn block_marker(kind: Kind, html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    let (open, close) = if kind == Kind::Old {
        (OPEN_DEL, "</del>")
    } else {
        (OPEN_INS, "</ins>")
    };
    format!("{open}\n{}\n{close}", indent_html(html, 1))
}

fn inert(html: &str) -> String {
    // The old region may display its safe classes, but cannot own any live target.
    // Compiled once: a deleted text run renders and cleans one fragment per token.
    static OWNERSHIP: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"\s(?:id|name|data-carve-[\w-]+|data-source-[\w-]+)="[^"]*""#)
            .expect("fixed regex")
    });
    OWNERSHIP.replace_all(html, "").into_owned()
}

impl Diff<'_> {
    fn old_options(&self) -> RenderOptions {
        let mut options = self.opts.clone();
        options.raw_html = false;
        options.roundtrip = false;
        options.source_lines = false;
        options.code_block_renderer = options.code_block_renderer.take().map(|renderer| {
            crate::options::CodeBlockRenderer::new(move |request| {
                renderer
                    .call(request.node, request.default_html)
                    .map(|html| crate::html::esc::text_str(&html))
            })
        });
        options
    }

    fn old_host(&self) -> Carve {
        let mut host = self.host.clone();
        host.diff_inert_renderer = true;
        host
    }

    fn notes(&self, before: &Tree, after: &Tree) -> Result<String, Error> {
        let mut old_options = self.old_options();
        old_options.heading_shift = self.live_opts.heading_shift;
        let old = note_section(&self.old_host().render_tree(before, &old_options)?);
        let next = note_section(&self.host.render_tree(after, self.live_opts)?);
        if old == next {
            return Ok(next);
        }
        Ok([
            block_marker(Kind::Old, &inert(&old)),
            block_marker(Kind::New, &next),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n"))
    }
    fn document(&self, old: &[Value], next: &[Value]) -> Result<String, Error> {
        if !self.opts.sections {
            return self.blocks(old, next);
        }
        let mut out = Vec::new();
        let mut levels: Vec<i64> = Vec::new();
        for step in align(old, next, Some(compatible)) {
            if let Some(heading) = step.next.filter(|n| kind(n) == "heading") {
                let html = if step.kind == Kind::New {
                    self.fragment(self.next, heading, false)?
                } else {
                    self.block(Step {
                        kind: step.kind,
                        old: step.old,
                        next: step.next,
                    })?
                };
                if let Some((open, body)) = heading_section(&html) {
                    let level = heading["level"].as_i64().unwrap_or(1);
                    while levels.last().is_some_and(|last| *last >= level) {
                        levels.pop();
                        out.push(format!("{}</section>", "  ".repeat(levels.len())));
                    }
                    out.push(format!("{}{}", "  ".repeat(levels.len()), open));
                    levels.push(level);
                    let body = if step.kind == Kind::New {
                        block_marker(Kind::New, &body)
                    } else {
                        body
                    };
                    out.push(indent_html(&body, depth(levels.len())));
                    continue;
                }
            }
            let html = self.block(step)?;
            if !html.is_empty() {
                out.push(indent_html(&html, depth(levels.len())));
            }
        }
        while !levels.is_empty() {
            levels.pop();
            out.push(format!("{}</section>", "  ".repeat(levels.len())));
        }
        Ok(out.join("\n"))
    }
    fn fragment(&self, doc: &Value, node: &Value, deleted: bool) -> Result<String, Error> {
        debug_assert!(std::ptr::eq(doc, self.old) || std::ptr::eq(doc, self.next));
        let (base, facts, internal_positions) = if std::ptr::eq(doc, self.old) {
            (
                &self.old_base,
                self.old_facts.as_ref(),
                self.old_internal_positions,
            )
        } else {
            (
                &self.next_base,
                self.next_facts.as_ref(),
                self.next_internal_positions,
            )
        };
        let tree = Tree::trusted_view(base.for_node(node), None)?;
        let mut options = if deleted {
            self.old_options()
        } else {
            self.opts.clone()
        };
        if self.nested.get() > 0 {
            options.sections = false;
        }
        let inert_host = deleted.then(|| {
            let mut host = self.old_host();
            host.diff_transformed_view = true;
            host
        });
        let host = inert_host
            .as_ref()
            .or(self.fragment_host.as_ref())
            .unwrap_or(self.host);
        let mut html = crate::resolve::fragment::Facts::scope(facts, internal_positions, || {
            host.render_tree(&tree, &options)
        })?;
        if let Some(at) = html.find("\n<section role=\"doc-endnotes\"") {
            html.truncate(at);
        }
        Ok(if deleted {
            compare::number_notes(node, self.old_tasks.restore(node, inert(&html)))
        } else {
            html
        })
    }

    fn inline_fragment(&self, doc: &Value, node: &Value, deleted: bool) -> Result<String, Error> {
        let para = json!({"type":"paragraph", "children": [node]});
        Ok(inside(&self.fragment(doc, &para, deleted)?).to_string())
    }

    fn text_diff(&self, a: &str, b: &str) -> Result<String, Error> {
        let old = tokens(a)
            .into_iter()
            .map(|s| json!({"type":"text", "value":s}))
            .collect::<Vec<_>>();
        let next = tokens(b)
            .into_iter()
            .map(|s| json!({"type":"text", "value":s}))
            .collect::<Vec<_>>();
        let mut out = String::new();
        let (mut removed, mut added) = (String::new(), String::new());
        for step in align(&old, &next, None) {
            match step.kind {
                Kind::Same => {
                    out.push_str(&marker(Kind::Old, &removed));
                    out.push_str(&marker(Kind::New, &added));
                    removed.clear();
                    added.clear();
                    out.push_str(&self.inline_fragment(
                        self.next,
                        step.next.expect("same"),
                        false,
                    )?);
                }
                Kind::Old => removed.push_str(&self.inline_fragment(
                    self.old,
                    step.old.expect("old"),
                    true,
                )?),
                Kind::New => added.push_str(&self.inline_fragment(
                    self.next,
                    step.next.expect("new"),
                    false,
                )?),
                Kind::Pair => {}
            }
        }
        out.push_str(&marker(Kind::Old, &removed));
        out.push_str(&marker(Kind::New, &added));
        Ok(out)
    }

    fn inlines(&self, old: &[Value], next: &[Value]) -> Result<String, Error> {
        let mut out = String::new();
        for step in align(old, next, Some(compatible)) {
            let html = match step.kind {
                Kind::Old => marker(
                    Kind::Old,
                    &self.inline_fragment(self.old, step.old.expect("old"), true)?,
                ),
                Kind::New => marker(
                    Kind::New,
                    &self.inline_fragment(self.next, step.next.expect("new"), false)?,
                ),
                Kind::Same => self.same_inline(step)?,
                Kind::Pair => {
                    self.paired_inline(step.old.expect("pair"), step.next.expect("pair"))?
                }
            };
            out.push_str(&html);
        }
        Ok(out)
    }

    fn paired_inline(&self, a: &Value, b: &Value) -> Result<String, Error> {
        if kind(a) == "text" {
            return self.text_diff(
                a["value"].as_str().unwrap_or(""),
                b["value"].as_str().unwrap_or(""),
            );
        }
        if a.get("children").is_some() && b.get("children").is_some() {
            let after = self.inline_fragment(self.next, b, false)?;
            return Ok(with_inside(
                &after,
                &self.inlines(children(a), children(b))?,
            ));
        }
        Ok(format!(
            "{}{}",
            marker(Kind::Old, &self.inline_fragment(self.old, a, true)?),
            marker(Kind::New, &self.inline_fragment(self.next, b, false)?)
        ))
    }
}

fn token_class(ch: char) -> u8 {
    if matches!(
        ch.get_major_category(),
        MajorCategory::L | MajorCategory::N | MajorCategory::M
    ) {
        0
    } else if ch.is_whitespace() {
        1
    } else if ch.get_major_category() == MajorCategory::P {
        2
    } else {
        3
    }
}

fn tokens(input: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last = None;
    for ch in input.chars() {
        let class = token_class(ch);
        if last == Some(class) {
            out.last_mut().expect("last exists").push(ch);
        } else {
            out.push(ch.to_string());
        }
        last = Some(class);
    }
    out
}
