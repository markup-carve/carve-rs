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
mod link;
mod old_identity;
mod plain;
mod profile;
mod resolution;

use compare::Authored;
use compare::{Source, compatible, equal, results_differ};
use fragment_context::{FragmentContext, fragment_base};
use identity::stable_fragment_positions;
use layout::indent_html;
use link::Pair;
use old_identity::map_live_tags;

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
    old_admonition_ranks: HashMap<usize, usize>,
    next_admonition_ranks: HashMap<usize, usize>,
    /// Set while the text of a changed link renders.
    link_notes: std::cell::RefCell<Option<link::LinkNotes>>,
    /// The node around the ones that render, where the profile writes it as plain text.
    plain: std::cell::RefCell<Option<plain::PlainNode>>,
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
        let before_view = self.diff_view(before, opts)?;
        let after_view = self.diff_view(after, opts)?;
        let (before_tree, old_internal_positions) = stable_fragment_positions(before_view);
        let (after_tree, next_internal_positions) = stable_fragment_positions(after_view);
        let (before_json, after_json) = (
            super::encode_tree(&before_tree),
            super::encode_tree(&after_tree),
        );
        let _headings = layout::heading_roles([&before_json, &after_json]);
        let mut old =
            super::deep_json(&before_json).map_err(|e| Error::option("before", e.to_string()))?;
        let mut next =
            super::deep_json(&after_json).map_err(|e| Error::option("after", e.to_string()))?;
        if equal(&old, &next) {
            return self.render_tree(after, opts);
        }
        let with_notes = link::has_notes(&before_json) || link::has_notes(&after_json);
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
            old_admonition_ranks: old_identity::admonition_ranks(&old),
            next_admonition_ranks: old_identity::admonition_ranks(&next),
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
            link_notes: std::cell::RefCell::default(),
            plain: std::cell::RefCell::default(),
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
        let html = old_identity::reconcile_if_needed(&diff, before, html)?;
        let html = reconcile_live(&html, &self.render_tree(after, opts)?);
        Ok(labels.restore(html))
    }

    fn diff_view(&self, tree: &Tree, opts: &RenderOptions) -> Result<Tree, Error> {
        match self.transformed_view(tree, opts)? {
            Some(view) => Ok(view),
            None => expanded(tree, opts),
        }
    }
}

/// The tree a render shows: its snippet uses expanded, as in carve-js `resolveDiffView`.
fn expanded(tree: &Tree, opts: &RenderOptions) -> Result<Tree, Error> {
    Tree::from_owned(
        crate::expanded_owned(tree.document(), opts),
        tree.top.clone(),
    )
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
    // C2-H-021: a heading below level six is a `div` with the heading role.
    static ELEMENT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"<(?:(p|h[1-6]|li|dt|dd)\b[^>]*|div\b[^>]*\srole="heading"[^>]*)>"#)
            .expect("fixed regex")
    });
    let Some(found) = ELEMENT.captures(html) else {
        return with_inside(html, body);
    };
    let start = found.get(0).expect("open").end();
    let close = match found.get(1) {
        Some(tag) => html[start..].find(&format!("</{}>", tag.as_str())),
        // Raw HTML in the heading can hold a `div` of its own.
        None => html[start..].rfind("</div>"),
    };
    let Some(close) = close else {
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

/// The section ends at the closing lines of its own column, as raw HTML in a note can hold a tag of any kind.
fn note_section(html: &str) -> &str {
    let Some(start) = html.find("<section role=\"doc-endnotes\"") else {
        return "";
    };
    let line = html[..start].rfind('\n').map_or(0, |at| at + 1);
    let indent = &html[line..start];
    let close = format!("\n{indent}  </ol>\n{indent}</section>");
    html[start..]
        .find(&close)
        .map_or("", |at| &html[start..start + at + close.len()])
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
        let deleted = || {
            let mut options = self.old_options();
            options.heading_shift = self.live_opts.heading_shift;
            self.old_host().render_tree(before, &options)
        };
        // The old side reports its losses under `strict_losses`, whether its notes changed or not.
        let strict = self.live_opts.strict_losses.then(deleted).transpose()?;
        let next = self.host.render_tree(after, self.live_opts)?;
        let next = note_section(&next);
        if self.same_notes(before, after, next)? {
            return Ok(next.to_string());
        }
        let old = strict.map_or_else(deleted, Ok)?;
        let old = note_section(&old);
        Ok([
            block_marker(Kind::Old, &inert(old)),
            block_marker(Kind::New, next),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n"))
    }

    /// C2-H-220: both sides under the same options, as a deleted region omits what a live one writes.
    fn same_notes(&self, before: &Tree, after: &Tree, next: &str) -> Result<bool, Error> {
        let mut options = self.live_opts.clone();
        options.strict_losses = false;
        options.roundtrip = false;
        options.source_lines = false;
        let old = self.host.render_tree(before, &options)?;
        let old = note_section(&old);
        if self.live_opts.roundtrip || self.live_opts.source_lines {
            return Ok(old == note_section(&self.host.render_tree(after, &options)?));
        }
        Ok(old == next)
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

    fn inline_fragment(&self, source: Source, node: &Value) -> Result<String, Error> {
        Ok(self.inline_html(source, node)?.html)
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
                    out.push_str(&self.inline_fragment(Source::Next, step.next.expect("same"))?);
                }
                Kind::Old => removed
                    .push_str(&self.inline_fragment(Source::Deleted, step.old.expect("old"))?),
                Kind::New => {
                    added.push_str(&self.inline_fragment(Source::Next, step.next.expect("new"))?);
                }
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
                Kind::Old => self.marked_inline(Kind::Old, step.old.expect("old"))?,
                Kind::New => self.marked_inline(Kind::New, step.next.expect("new"))?,
                Kind::Same => self.same_inline(step)?,
                Kind::Pair => self.paired_inline(Pair {
                    old: step.old.expect("pair"),
                    next: step.next.expect("pair"),
                })?,
            };
            out.push_str(&html);
        }
        Ok(out)
    }

    fn paired_inline(&self, pair: Pair<'_>) -> Result<String, Error> {
        let Pair { old: a, next: b } = pair;
        if kind(a) == "text" {
            return self.text_diff(
                a["value"].as_str().unwrap_or(""),
                b["value"].as_str().unwrap_or(""),
            );
        }
        // Its body stands in the endnotes; its place writes a note mark alone.
        if kind(a) == "inline_footnote" && kind(b) == "inline_footnote" {
            return self.same_inline(Step {
                kind: Kind::Same,
                old: Some(a),
                next: Some(b),
            });
        }
        if a.get("children").is_none() || b.get("children").is_none() {
            return self.replaced_inline(pair);
        }
        if let Some(text) = self.paired_plain_text(pair)? {
            return Ok(text);
        }
        if kind(b) == "link" {
            return self.paired_link(pair);
        }
        let after = self.inline_fragment(Source::Next, b)?;
        Ok(with_inside(
            &after,
            &self.inlines(children(a), children(b))?,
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
