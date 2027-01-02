//! Readable HTML changes between two trees (C2-H-219 to C2-H-222).
// Alignment indices are bounded by their slice lengths, and the remaining
// expectations are for fixed regexes and Step variants constructed here.
#![allow(clippy::indexing_slicing, clippy::expect_used)]

mod blocks;
mod bodies;
mod compare;
mod copies;
mod document;
mod fragment_context;
mod identity;
mod includes;
mod inlines;
mod items;
mod layout;
mod lcs;
mod link;
mod old_identity;
mod outline;
mod profile;
mod resolution;
mod side;

use compare::Authored;
use compare::{ChangedDefinitions, Source, compatible, equal};
use fragment_context::{FragmentContext, fragment_base};
use identity::stable_fragment_positions;
use includes::{Files, Scopes};
use layout::indent_html;
use old_identity::map_live_tags;
use side::Side;

use super::deep_view::{grows, on_deep_stack};
use super::{Carve, Error, RenderOptions, Tree};
use crate::resolve::files::COPY_FILE;
use crate::snippet::expand::Kept;
use crate::snippet::expand::fragment::{self, Carriers};
use serde_json::Value;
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
    old_side: Side,
    next_side: Side,
    opts: &'a RenderOptions,
    live_opts: &'a RenderOptions,
    old_tasks: profile::OldTasks,
    /// Blocks inside a container: headings there render without a section wrapper.
    nested: std::cell::Cell<usize>,
    bodies: bodies::Bodies,
    /// The definitions that differ, whose anchored uses may render differently.
    changed: ChangedDefinitions,
    scopes: Scopes,
    old_admonition_ranks: HashMap<usize, usize>,
    next_admonition_ranks: HashMap<usize, usize>,
    /// Set while the text of a changed link renders.
    link_notes: std::cell::RefCell<Option<link::LinkNotes>>,
    /// The nodes in the outermost changed pair of inline nodes, empty outside one.
    fingerprints: std::cell::RefCell<compare::Fingerprints>,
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
        let deep = |tree: &Tree| grows(&tree.document().children);
        if deep(before) || deep(after) {
            on_deep_stack(|| self.render_diff_inner(before, after, opts))
        } else {
            self.render_diff_inner(before, after, opts)
        }
    }

    fn render_diff_inner(
        &self,
        before: &Tree,
        after: &Tree,
        opts: &RenderOptions,
    ) -> Result<String, Error> {
        let (before_tree, old_internal_positions, old_kept) = self.diff_view(before, opts)?;
        let (after_tree, next_internal_positions, next_kept) = self.diff_view(after, opts)?;
        let (before_json, after_json) = (
            super::encode_tree(&before_tree),
            super::encode_tree(&after_tree),
        );
        let _headings = layout::heading_roles([&before_json, &after_json]);
        let mut old =
            super::deep_json(&before_json).map_err(|e| Error::option("before", e.to_string()))?;
        let mut next =
            super::deep_json(&after_json).map_err(|e| Error::option("after", e.to_string()))?;
        let has_files = [&before_json, &after_json]
            .into_iter()
            .any(|json| includes::any_in(json));
        let includes = has_files && crate::export::profile::admits_block(opts.profile, "include");
        if equal(&old, &next, includes) {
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
        let facts = |tree: &Tree, internal_positions| {
            crate::resolve::fragment::Facts::scope(None, internal_positions, || {
                fragment_host
                    .as_ref()
                    .unwrap_or(self)
                    .fragment_facts(tree, &compared_opts)
            })
        };
        let old_facts = facts(&before_tree, old_internal_positions);
        let next_facts = facts(&after_tree, next_internal_positions);
        // The degraded trees still resolve against the authored definitions, which the profile drops.
        let (old_base, next_base) = (fragment_base(&old), fragment_base(&next));
        let facts = [&old_facts, &next_facts];
        let changed = ChangedDefinitions::between([&old, &next], has_files, facts);
        let (old_authored, old_carriers) =
            copied(&before_tree, &before_json, &mut old, old_kept, opts);
        let (next_authored, next_carriers) =
            copied(&after_tree, &after_json, &mut next, next_kept, opts);
        // C2-H-219: the trees are compared in the form the profile writes them (C2-H-165).
        let next_view = self.profile_view(
            &mut next,
            after,
            &compared_opts,
            next_facts.as_ref(),
            next_internal_positions,
        )?;
        let old_view = self.profile_view(
            &mut old,
            before,
            &compared_opts,
            old_facts.as_ref(),
            old_internal_positions,
        )?;
        let (old_files, next_files) = (Files::of(&old, has_files), Files::of(&next, has_files));
        let diff = Diff {
            scopes: Scopes::between(&old_files, &next_files),
            host: self,
            fragment_host,
            old: &old,
            next: &next,
            changed,
            old_admonition_ranks: old_identity::admonition_ranks(&old),
            next_admonition_ranks: old_identity::admonition_ranks(&next),
            old_side: Side {
                base: FragmentContext::new(old_base),
                files: old_files,
                authored: old_authored,
                facts: old_facts,
                internal_positions: old_internal_positions,
                hidden: old_view.hidden,
                carriers: old_carriers,
            },
            next_side: Side {
                base: FragmentContext::new(next_base),
                files: next_files,
                authored: next_authored,
                facts: next_facts,
                internal_positions: next_internal_positions,
                hidden: next_view.hidden,
                carriers: next_carriers,
            },
            opts: &compared_opts,
            live_opts: opts,
            old_tasks: profile::OldTasks::new(old_view.labels, &old),
            nested: std::cell::Cell::new(0),
            bodies: bodies::Bodies::default(),
            link_notes: std::cell::RefCell::default(),
            fingerprints: std::cell::RefCell::default(),
        };
        diff.check_lost(&old_view.lost)?;
        let html = diff.page(before, after, with_notes)?;
        let html = old_identity::reconcile_if_needed(&diff, before, html)?;
        let html = reconcile_live(&html, &self.render_tree(after, opts)?);
        Ok(next_view.labels.restore(html))
    }

    /// The tree that a render shows, whether it has internal positions, and what its snippet copies carry.
    fn diff_view(&self, tree: &Tree, opts: &RenderOptions) -> Result<(Tree, bool, Kept), Error> {
        let (view, kept) = match self.transformed_view(tree, opts)? {
            Some(view) => view,
            // The profile reads what the resolution found, which a supplied tree can lack.
            None if opts.profile != crate::options::Profile::Full => {
                let (view, _, kept) =
                    crate::resolved_owned_expanded(tree.document(), opts, &mut Vec::new());
                (Tree::from_owned(view, tree.top.clone())?, kept)
            }
            None => expanded(tree, opts)?,
        };
        let (view, internal_positions) = stable_fragment_positions(view);
        Ok((copies::name_files(view), internal_positions, kept))
    }
}

/// The tree a render shows: its snippet uses expanded, as in carve-js `resolveDiffView`.
fn expanded(tree: &Tree, opts: &RenderOptions) -> Result<(Tree, Kept), Error> {
    let (view, kept) = crate::expanded_owned(tree.document(), opts);
    Ok((Tree::from_owned(view, tree.top.clone())?, kept))
}

/// The files that copies in `view` name, and what its snippet copies carry. `json` is its JSON text and `doc` its value,
/// which loses the includes that only resolve copies. The profile can write the others as text.
fn copied(
    view: &Tree,
    json: &str,
    doc: &mut Value,
    kept: Kept,
    opts: &RenderOptions,
) -> (Option<Files>, Option<std::rc::Rc<Carriers>>) {
    let files = json.contains(COPY_FILE).then(|| Files::of(doc, true));
    let carriers = snippet_carriers(view, kept, doc, opts);
    copies::drop_restored(doc, view);
    (files, carriers)
}

/// Enters the snippet carriers that the expansion of `view` left into its JSON, which only `roundtrip` writes (C2-H-215).
fn snippet_carriers(
    view: &Tree,
    kept: Kept,
    json: &mut Value,
    opts: &RenderOptions,
) -> Option<std::rc::Rc<Carriers>> {
    if !opts.roundtrip || kept.is_empty() {
        return None;
    }
    let arena = crate::Arena::new();
    let nodes: &[_] = view.document().in_arena_deep(&arena).children;
    let _side = crate::snippet::expand::restore(nodes, kept);
    Carriers::enter(nodes, json)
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

fn gap<'a>(old: &[&'a Value], next: &[&'a Value], can_pair: CanPair) -> Vec<Step<'a>> {
    let mut out = Vec::new();
    let mut search = 0;
    for a in old {
        let found =
            can_pair.and_then(|can_pair| (search..next.len()).find(|&j| can_pair(a, next[j])));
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
                next: Some(next[j]),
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

fn align<'a, I: IntoIterator<Item = &'a Value>>(
    old: I,
    next: impl IntoIterator<Item = I::Item>,
    can_pair: CanPair,
) -> Vec<Step<'a>> {
    align_known(old, next, can_pair, &compare::Fingerprints::new())
}

fn align_known<'a, I: IntoIterator<Item = &'a Value>>(
    old: I,
    next: impl IntoIterator<Item = I::Item>,
    can_pair: CanPair,
    known: &compare::Fingerprints,
) -> Vec<Step<'a>> {
    let (old, next): (Vec<_>, Vec<_>) = (old.into_iter().collect(), next.into_iter().collect());
    let key = |node| Authored::new(node, known);
    let old_keys = old.iter().copied().map(key).collect::<Vec<_>>();
    let next_keys = next.iter().copied().map(key).collect::<Vec<_>>();
    let runs = lcs::Runs::of(&old_keys, &next_keys);
    let found = if runs.middle_pairs(old.len(), next.len()) <= 4_096 {
        lcs::align_between(&old_keys, &next_keys, runs)
    } else {
        let old_hashes = old_keys
            .iter()
            .map(Authored::fingerprint)
            .collect::<Vec<_>>();
        let next_hashes = next_keys
            .iter()
            .map(Authored::fingerprint)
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
            old: Some(old[o]),
            next: Some(next[n]),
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
    // Text and values may read like an attribute, so only tags are cleaned and each value is read whole.
    static TAG_AND_OWNERSHIP: LazyLock<[regex::Regex; 2]> = LazyLock::new(|| {
        [
            r#"<[A-Za-z](?:"[^"]*"|[^">])*>"#,
            r#"(?:\s(?:id|name|data-carve-[\w-]+|data-source-[\w-]+))?="[^"]*""#,
        ]
        .map(|pattern| regex::Regex::new(pattern).expect("fixed regex"))
    });
    let [tag, ownership] = &*TAG_AND_OWNERSHIP;
    tag.replace_all(html, |tag: &regex::Captures<'_>| {
        let kept = |found: &regex::Captures<'_>| {
            let other = found[0].starts_with('=');
            if other {
                found[0].to_string()
            } else {
                String::new()
            }
        };
        ownership.replace_all(&tag[0], kept).into_owned()
    })
    .into_owned()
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

    fn side(&self, source: Source) -> &Side {
        match source {
            Source::Next => &self.next_side,
            _ => &self.old_side,
        }
    }

    fn fragment(&self, source: Source, node: &Value) -> Result<String, Error> {
        self.fragment_of(source, node, node.clone())
    }

    /// The HTML of `part`, which stands for `node` of the tree of `source`.
    fn fragment_of(&self, source: Source, node: &Value, part: Value) -> Result<String, Error> {
        let side = self.side(source);
        let view = side.around(node, part);
        let html = side.resolved(|| self.rendered(source, view))?;
        Ok(if source == Source::Deleted {
            compare::number_notes(node, self.old_tasks.restore(node, inert(&html)))
        } else {
            html
        })
    }

    /// The HTML of `view`, which holds blocks of the tree of `source`.
    fn rendered(&self, source: Source, view: Value) -> Result<String, Error> {
        let deleted = source == Source::Deleted;
        let (tree, carried) = self.side(source).tree(view, deleted)?;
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
        let mut html = fragment::scope(carried, || host.render_tree(&tree, &options))?;
        if let Some(at) = html.find("\n<section role=\"doc-endnotes\"") {
            html.truncate(at);
        }
        Ok(html)
    }

    fn inline_fragment(&self, source: Source, node: &Value) -> Result<String, Error> {
        Ok(self.inline_html(source, node)?.html)
    }
}
