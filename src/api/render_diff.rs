//! Readable HTML changes between two trees (C2-H-219 to C2-H-222).
// Alignment indices are bounded by their slice lengths, and the remaining
// expectations are for fixed regexes and Step variants constructed here.
#![allow(clippy::indexing_slicing, clippy::expect_used)]

use super::{Carve, Error, Options, Tree};
use finl_unicode::categories::{CharacterCategories, MajorCategory};
use serde_json::{Value, json};
use std::collections::HashMap;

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
    old: &'a Value,
    next: &'a Value,
    /// Each side without its blocks but with its definitions, which every fragment renders with.
    old_base: Value,
    next_base: Value,
    opts: &'a Options,
    old_tasks: super::render_diff_profile::OldTasks,
}

/// Renders the change from `before` to `after` as a safe HTML fragment.
/// The trees are left unchanged and ordinary render options apply.
///
/// # Errors
///
/// Returns the same render or tree errors as [`super::render_tree`].
pub fn render_diff(before: &Tree, after: &Tree, opts: &Options) -> Result<String, Error> {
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
        opts: &Options,
    ) -> Result<String, Error> {
        let mut old = super::deep_json(&super::encode_tree(&expanded(before, opts)?))
            .map_err(|e| Error::option("before", e.to_string()))?;
        let mut next = super::deep_json(&super::encode_tree(&expanded(after, opts)?))
            .map_err(|e| Error::option("after", e.to_string()))?;
        if equal(&old, &next) {
            return self.render_tree(after, opts);
        }
        let with_notes = children(&old)
            .iter()
            .chain(children(&next))
            .any(|n| kind(n) == "footnote");
        // C2-H-219: the blocks are compared in the form the profile writes them (C2-H-165).
        let labels = self.degrade_profile_blocks(&mut next, after, opts)?;
        let old_labels = self.degrade_profile_blocks(&mut old, before, opts)?;
        let diff = Diff {
            host: self,
            old: &old,
            next: &next,
            old_base: fragment_base(&old),
            next_base: fragment_base(&next),
            opts,
            old_tasks: super::render_diff_profile::OldTasks::new(old_labels, &old),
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
fn expanded(tree: &Tree, opts: &Options) -> Result<Tree, Error> {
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
    let definitions = children(doc)
        .iter()
        .filter(|n| {
            matches!(
                kind(n),
                "link_reference_definition"
                    | "footnote"
                    | "citation_definition"
                    | "abbreviation_definition"
            )
        })
        .cloned()
        .collect();
    base.insert("children".into(), Value::Array(definitions));
    Value::Object(base)
}

fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn kind(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

fn normalized(value: &Value, compatible: bool) -> Value {
    match value {
        Value::Array(items) => {
            Value::Array(items.iter().map(|x| normalized(x, compatible)).collect())
        }
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, part) in map {
                if matches!(
                    key.as_str(),
                    "pos" | "segments" | "srcByteLength" | "generatedId"
                ) {
                    continue;
                }
                if compatible
                    && matches!(
                        key.as_str(),
                        "children" | "fallback" | "title" | "short" | "prefix" | "suffix"
                    )
                {
                    continue;
                }
                if compatible && key == "value" && kind(value) == "text" {
                    continue;
                }
                out.insert(key.clone(), normalized(part, compatible));
            }
            Value::Object(out)
        }
        _ => value.clone(),
    }
}

fn equal(a: &Value, b: &Value) -> bool {
    normalized(a, false) == normalized(b, false)
}
fn compatible(a: &Value, b: &Value) -> bool {
    kind(a) == kind(b) && normalized(a, true) == normalized(b, true)
}

fn scores(old: &[Value], next: &[Value]) -> Vec<u32> {
    let width = next.len() + 1;
    let mut scores = vec![0; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..next.len()).rev() {
            scores[i * width + j] = if old[i] == next[j] {
                scores[(i + 1) * width + j + 1] + 1
            } else {
                scores[(i + 1) * width + j].max(scores[i * width + j + 1])
            };
        }
    }
    scores
}

fn anchors(old: &[Value], next: &[Value]) -> Vec<(usize, usize)> {
    let old = old.iter().map(|n| normalized(n, false)).collect::<Vec<_>>();
    let next = next
        .iter()
        .map(|n| normalized(n, false))
        .collect::<Vec<_>>();
    if old.len().saturating_mul(next.len()) > 4_000_000 {
        return packed_anchors(&old, &next);
    }
    let width = next.len() + 1;
    let score = scores(&old, &next);
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while score[i * width + j] > 0 {
        let left = score[i * width + j];
        let mut found = None;
        for oi in i..old.len() {
            if score[oi * width + j] < left {
                break;
            }
            for nj in j..next.len() {
                if old[oi] == next[nj] && score[(oi + 1) * width + nj + 1] == left - 1 {
                    found = Some((oi, nj));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let Some((oi, nj)) = found else {
            break;
        };
        out.push((oi, nj));
        i = oi + 1;
        j = nj + 1;
    }
    out
}

fn packed_anchors(old: &[Value], next: &[Value]) -> Vec<(usize, usize)> {
    let width = next.len();
    let mut directions = vec![0u8; old.len().saturating_mul(width).div_ceil(4)];
    let mut following = vec![0u32; width + 1];
    let mut current = vec![0u32; width + 1];
    for i in (0..old.len()).rev() {
        let mut can_match_right = false;
        for j in (0..width).rev() {
            let diagonal = old[i] == next[j];
            let value = if diagonal {
                following[j + 1] + 1
            } else {
                following[j].max(current[j + 1])
            };
            current[j] = value;
            let can_match = diagonal || (value == current[j + 1] && can_match_right);
            let at = i * width + j;
            directions[at >> 2] |=
                (if diagonal { 2 } else { u8::from(can_match) }) << ((at & 3) * 2);
            can_match_right = can_match;
        }
        std::mem::swap(&mut following, &mut current);
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < old.len() && j < width {
        let at = i * width + j;
        match (directions[at >> 2] >> ((at & 3) * 2)) & 3 {
            2 => {
                out.push((i, j));
                i += 1;
                j += 1;
            }
            1 => j += 1,
            _ => i += 1,
        }
    }
    out
}

fn gap<'a>(
    old: &'a [Value],
    next: &'a [Value],
    can_pair: impl Fn(&Value, &Value) -> bool,
) -> Vec<Step<'a>> {
    let mut out = Vec::new();
    let mut search = 0;
    for a in old {
        let found = (search..next.len()).find(|&j| can_pair(a, &next[j]));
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

fn align<'a>(
    old: &'a [Value],
    next: &'a [Value],
    can_pair: impl Fn(&Value, &Value) -> bool + Copy,
) -> Vec<Step<'a>> {
    let mut out = Vec::new();
    let mut head = 0;
    while head < old.len() && head < next.len() && equal(&old[head], &next[head]) {
        out.push(Step {
            kind: Kind::Same,
            old: Some(&old[head]),
            next: Some(&next[head]),
        });
        head += 1;
    }
    let mut tail = 0;
    while tail < old.len() - head
        && tail < next.len() - head
        && equal(&old[old.len() - 1 - tail], &next[next.len() - 1 - tail])
    {
        tail += 1;
    }
    let old_mid = &old[head..old.len() - tail];
    let next_mid = &next[head..next.len() - tail];
    let mut oi = 0;
    let mut ni = 0;
    for (o, n) in anchors(old_mid, next_mid) {
        out.extend(gap(&old_mid[oi..o], &next_mid[ni..n], can_pair));
        out.push(Step {
            kind: Kind::Same,
            old: Some(&old_mid[o]),
            next: Some(&next_mid[n]),
        });
        oi = o + 1;
        ni = n + 1;
    }
    out.extend(gap(&old_mid[oi..], &next_mid[ni..], can_pair));
    for i in 0..tail {
        out.push(Step {
            kind: Kind::Same,
            old: Some(&old[old.len() - tail + i]),
            next: Some(&next[next.len() - tail + i]),
        });
    }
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

fn replace_item_text(html: &str, body: &str) -> String {
    let re = regex::Regex::new(r"<input\b[^>]*>").expect("fixed control regex");
    if let Some(control) = re.find(html) {
        replace_text_element(html, &format!("{} {body}", control.as_str()))
    } else {
        replace_text_element(html, body)
    }
}

fn indent_after_first(html: &str, spaces: usize) -> String {
    let pad = " ".repeat(spaces);
    html.split('\n')
        .enumerate()
        .map(|(i, line)| {
            if i == 0 {
                line.to_string()
            } else {
                format!("{pad}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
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
    let nested = body
        .lines()
        .map(|line| format!("  {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("{}\n{}\n{}", &html[..open_end], nested, &html[close..])
}

fn captioned_quote(html: &str) -> String {
    html.replace("  <blockquote><p>", "  <blockquote>\n    <p>")
        .replace("</p></blockquote>", "</p>\n  </blockquote>")
}

fn indent_html(html: &str, level: usize) -> String {
    let pad = "  ".repeat(level);
    html.split('\n')
        .map(|line| {
            if line.trim_start().starts_with('<') && !line.starts_with("</code>") {
                format!("{pad}{line}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn heading_section(html: &str) -> Option<(String, String)> {
    let first = html.find('\n')?;
    let last = html.rfind('\n')?;
    if last <= first || !html.ends_with("</section>") {
        return None;
    }
    let body = html[first + 1..last]
        .lines()
        .map(|line| line.strip_prefix("  ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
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
    let content = html
        .lines()
        .map(|line| {
            if line.trim_start().starts_with('<') && !line.starts_with("</code>") {
                format!("  {line}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("{open}\n{content}\n{close}")
}

fn inert(html: &str) -> String {
    // The old region may display its safe classes, but cannot own any live target.
    let re = regex::Regex::new(r#"\s(?:id|name|data-carve-[\w-]+|data-source-[\w-]+)="[^"]*""#)
        .expect("fixed regex");
    re.replace_all(html, "").into_owned()
}

impl Diff<'_> {
    fn old_options(&self) -> Options {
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
        let old = note_section(&self.old_host().render_tree(before, &self.old_options())?);
        let next = note_section(&self.host.render_tree(after, self.opts)?);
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
        for step in align(old, next, compatible) {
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
                    out.push(indent_html(&body, levels.len()));
                    continue;
                }
            }
            let html = self.block(step)?;
            if !html.is_empty() {
                out.push(indent_html(&html, levels.len()));
            }
        }
        while !levels.is_empty() {
            levels.pop();
            out.push(format!("{}</section>", "  ".repeat(levels.len())));
        }
        Ok(out.join("\n"))
    }
    fn fragment(&self, doc: &Value, node: &Value, deleted: bool) -> Result<String, Error> {
        let base = if std::ptr::eq(doc, self.old) {
            &self.old_base
        } else if std::ptr::eq(doc, self.next) {
            &self.next_base
        } else {
            &fragment_base(doc)
        };
        let mut one = base.clone();
        if let Some(Value::Array(kept)) = one.get_mut("children") {
            kept.insert(0, node.clone());
        }
        let tree = Tree::from_value(&one)?;
        let options = if deleted {
            self.old_options()
        } else {
            self.opts.clone()
        };
        let inert_host = deleted.then(|| self.old_host());
        let host = inert_host.as_ref().unwrap_or(self.host);
        let mut html = host.render_tree(&tree, &options)?;
        if let Some(at) = html.find("\n<section role=\"doc-endnotes\"") {
            html.truncate(at);
        }
        Ok(if deleted {
            self.old_tasks.restore(node, inert(&html))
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
        for step in align(&old, &next, |_, _| false) {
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
        for step in align(old, next, compatible) {
            let html = match step.kind {
                Kind::Old => marker(
                    Kind::Old,
                    &self.inline_fragment(self.old, step.old.expect("old"), true)?,
                ),
                Kind::New => marker(
                    Kind::New,
                    &self.inline_fragment(self.next, step.next.expect("new"), false)?,
                ),
                Kind::Same => self.inline_fragment(self.next, step.next.expect("same"), false)?,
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

    fn blocks(&self, old: &[Value], next: &[Value]) -> Result<String, Error> {
        let mut out = Vec::new();
        for step in align(old, next, compatible) {
            let html = self.block(step)?;
            if !html.is_empty() {
                out.push(html);
            }
        }
        Ok(out.join("\n"))
    }

    fn block(&self, step: Step<'_>) -> Result<String, Error> {
        match step.kind {
            Kind::Old => Ok(block_marker(
                Kind::Old,
                &self.fragment(self.old, step.old.expect("old"), true)?,
            )),
            Kind::New => Ok(block_marker(
                Kind::New,
                &self.fragment(self.next, step.next.expect("new"), false)?,
            )),
            Kind::Same => self.fragment(self.next, step.next.expect("same"), false),
            Kind::Pair => self.paired_block(step.old.expect("pair"), step.next.expect("pair")),
        }
    }

    fn paired_block(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let after = self.fragment(self.next, b, false)?;
        if matches!(kind(b), "paragraph" | "heading" | "cell_paragraph") {
            return self.paired_text_block(a, b, &after);
        }
        if kind(b) == "table" {
            return self.table(a, b);
        }
        if kind(b) == "block_quote" {
            return self.paired_quote(a, b, &after);
        }
        if kind(b) == "list" {
            return self.list(a, b);
        }
        if kind(b) == "definition_list" {
            return self.definition_list(a, b);
        }
        // A definition renders nothing in place, so its change writes nothing.
        Ok([
            block_marker(Kind::Old, &self.fragment(self.old, a, true)?),
            block_marker(Kind::New, &after),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n"))
    }

    fn paired_text_block(&self, a: &Value, b: &Value, after: &str) -> Result<String, Error> {
        if after.starts_with("<figure") || after.starts_with("<img") {
            if !equal(&a["children"], &b["children"]) {
                return Ok(format!(
                    "{}\n{}",
                    block_marker(Kind::Old, &self.fragment(self.old, a, true)?),
                    block_marker(Kind::New, after)
                ));
            }
            return self.caption_diff(after, a, b);
        }
        Ok(replace_text_element(
            after,
            &self.inlines(children(a), children(b))?,
        ))
    }

    fn paired_quote(&self, a: &Value, b: &Value, after: &str) -> Result<String, Error> {
        let old_children = children(a);
        let next_children = children(b);
        if old_children.len() == 1
            && next_children.len() == 1
            && kind(&old_children[0]) == "paragraph"
            && kind(&next_children[0]) == "paragraph"
        {
            let mut html = replace_text_element(
                after,
                &self.inlines(children(&old_children[0]), children(&next_children[0]))?,
            );
            if after.starts_with("<figure") {
                html = captioned_quote(&html);
            }
            return self.caption_diff(&html, a, b);
        }
        let html = quote_body(after, &self.blocks(old_children, next_children)?);
        self.caption_diff(&html, a, b)
    }

    fn list_item(&self, list: &Value, item: &Value, deleted: bool) -> Result<String, Error> {
        let mut one = list.clone();
        one["children"] = json!([item]);
        let mut html = self.fragment(if deleted { self.old } else { self.next }, &one, deleted)?;
        if deleted {
            html = self.old_tasks.restore(item, html);
        }
        let Some(start) = html.find("<li") else {
            return Ok(String::new());
        };
        let Some(end) = html.rfind("</li>") else {
            return Ok(String::new());
        };
        Ok(html[start..end + 5].to_string())
    }

    fn list(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let html = self.fragment(self.next, b, false)?;
        let mut items = Vec::new();
        let mut live_index = 0i64;
        let mut removed = false;
        let ordered = b.pointer("/marker/kind").and_then(Value::as_str) == Some("ordered");
        let start = b
            .pointer("/marker/start")
            .and_then(Value::as_i64)
            .unwrap_or(1);
        for step in align(children(a), children(b), compatible) {
            let has_next = step.next.is_some();
            if step.kind == Kind::Old {
                removed = true;
            }
            let mut item = self.list_item_step(a, b, step)?;
            if has_next {
                if removed && ordered {
                    item = set_li_value(&item, start + live_index);
                }
                live_index += 1;
            }
            items.push(item);
        }
        let Some(first) = html.find("<li") else {
            return Ok(html);
        };
        let Some(last) = html.rfind("</li>") else {
            return Ok(html);
        };
        let line = html[..first].rfind('\n').map_or(first, |n| n + 1);
        let body = items
            .iter()
            .map(|item| format!("  {item}"))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(format!("{}{}{}", &html[..line], body, &html[last + 5..]))
    }

    fn list_item_step(&self, a: &Value, b: &Value, step: Step<'_>) -> Result<String, Error> {
        match step.kind {
            Kind::Old => {
                let old = self.list_item(a, step.old.expect("old"), true)?;
                Ok(with_inside(&old, &marker(Kind::Old, inside(&old))))
            }
            Kind::New => {
                let next = self.list_item(b, step.next.expect("new"), false)?;
                Ok(with_inside(&next, &marker(Kind::New, inside(&next))))
            }
            Kind::Same => self.list_item(b, step.next.expect("same"), false),
            Kind::Pair => {
                self.paired_list_item(a, b, step.old.expect("pair"), step.next.expect("pair"))
            }
        }
    }

    fn paired_list_item(
        &self,
        a: &Value,
        b: &Value,
        old: &Value,
        next: &Value,
    ) -> Result<String, Error> {
        let next_html = self.list_item(b, next, false)?;
        let (old_first, next_first) = (children(old).first(), children(next).first());
        if children(old).len() == 1
            && children(next).len() == 1
            && old_first.is_some_and(|x| kind(x) == "paragraph")
            && next_first.is_some_and(|x| kind(x) == "paragraph")
        {
            let body = self.inlines(
                children(old_first.expect("paragraph")),
                children(next_first.expect("paragraph")),
            )?;
            return Ok(replace_item_text(&next_html, &body));
        }
        let old_html = self.list_item(a, old, true)?;
        let before = indent_after_first(inside(&old_html), 2);
        let after = indent_after_first(inside(&next_html), 2);
        Ok(with_inside(
            &next_html,
            &format!(
                "{}{}",
                marker(Kind::Old, &before),
                marker(Kind::New, &after)
            ),
        ))
    }

    fn definition_element(
        &self,
        list: &Value,
        item: &Value,
        deleted: bool,
    ) -> Result<String, Error> {
        let mut one = list.clone();
        one["children"] = json!([item]);
        let mut html = self.fragment(if deleted { self.old } else { self.next }, &one, deleted)?;
        if deleted {
            html = self.old_tasks.restore(item, html);
        }
        let tag = if kind(item) == "definition_term" {
            "dt"
        } else {
            "dd"
        };
        let re = regex::Regex::new(&format!(r"(?s)<{tag}[^>]*>.*?</{tag}>"))
            .expect("fixed definition regex");
        Ok(re
            .find(&html)
            .map_or(String::new(), |m| m.as_str().to_string()))
    }

    fn definition_list(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let html = self.fragment(self.next, b, false)?;
        let mut parts = Vec::new();
        for step in align(children(a), children(b), compatible) {
            let part = match step.kind {
                Kind::Old => {
                    let old = self.definition_element(a, step.old.expect("old"), true)?;
                    with_inside(&old, &marker(Kind::Old, inside(&old)))
                }
                Kind::New => {
                    let next = self.definition_element(b, step.next.expect("new"), false)?;
                    with_inside(&next, &marker(Kind::New, inside(&next)))
                }
                Kind::Same => self.definition_element(b, step.next.expect("same"), false)?,
                Kind::Pair => {
                    self.paired_definition(a, b, step.old.expect("pair"), step.next.expect("pair"))?
                }
            };
            parts.push(format!("  {part}"));
        }
        Ok(with_inside(&html, &format!("\n{}\n", parts.join("\n"))))
    }

    fn paired_definition(
        &self,
        a: &Value,
        b: &Value,
        old: &Value,
        next: &Value,
    ) -> Result<String, Error> {
        let before = self.definition_element(a, old, true)?;
        let after = self.definition_element(b, next, false)?;
        let left = if kind(old) == "definition_term" {
            Some(children(old))
        } else {
            children(old)
                .first()
                .filter(|n| kind(n) == "paragraph")
                .map(children)
        };
        let right = if kind(next) == "definition_term" {
            Some(children(next))
        } else {
            children(next)
                .first()
                .filter(|n| kind(n) == "paragraph")
                .map(children)
        };
        if let (Some(left), Some(right)) = (left, right) {
            return Ok(with_inside(&after, &self.inlines(left, right)?));
        }
        Ok(format!(
            "{}{}",
            with_inside(&before, &marker(Kind::Old, inside(&before))),
            with_inside(&after, &marker(Kind::New, inside(&after)))
        ))
    }

    fn table(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let mut html = self.fragment(self.next, b, false)?;
        // A profile that writes no table leaves no row slots to mark.
        if !html.contains("<table") {
            return self.caption_diff(&html, a, b);
        }
        for (name, tag) in [
            ("table_head", "thead"),
            ("table_body", "tbody"),
            ("table_foot", "tfoot"),
        ] {
            let old_group = children(a).iter().find(|n| kind(n) == name);
            let next_group = children(b).iter().find(|n| kind(n) == name);
            if old_group.is_none() && next_group.is_none() {
                continue;
            }
            let empty = json!({"type": name, "children": []});
            let old_group = old_group.unwrap_or(&empty);
            let next_group = next_group.unwrap_or(&empty);
            let rows = self.group_rows(a, b, old_group, next_group)?;
            let body = rows
                .iter()
                .map(|row| format!("    {}", row.replace('\n', "\n    ")))
                .collect::<Vec<_>>()
                .join("\n");
            let group = format!("  <{tag}>\n{body}\n  </{tag}>");
            let re = regex::Regex::new(&format!(r"(?s)  <{tag}[^>]*>.*?  </{tag}>"))
                .expect("fixed group regex");
            if re.is_match(&html) {
                html = re.replace(&html, regex::NoExpand(&group)).into_owned();
            } else {
                let anchor = if tag == "thead" {
                    ["  <tbody", "  <tfoot"]
                        .into_iter()
                        .find_map(|s| html.find(s))
                } else if tag == "tbody" {
                    html.find("  <tfoot")
                } else {
                    None
                };
                let at = anchor.unwrap_or_else(|| html.rfind("</table>").unwrap_or(html.len()));
                html.insert_str(at, &format!("{group}\n"));
            }
        }
        self.caption_diff(&html, a, b)
    }

    fn row_html(
        &self,
        table: &Value,
        group: &Value,
        row: &Value,
        deleted: bool,
    ) -> Result<String, Error> {
        let mut one_table = table.clone();
        let mut one_group = group.clone();
        one_group["children"] = json!([row]);
        if let Some(parts) = one_table.get_mut("children").and_then(Value::as_array_mut) {
            if let Some(part) = parts.iter_mut().find(|n| kind(n) == kind(group)) {
                *part = one_group;
            } else {
                parts.push(one_group);
            }
        }
        let html = self.fragment(
            if deleted { self.old } else { self.next },
            &one_table,
            deleted,
        )?;
        let tag = match kind(group) {
            "table_head" => "thead",
            "table_body" => "tbody",
            _ => "tfoot",
        };
        let section = html
            .find(&format!("<{tag}"))
            .map_or(html.as_str(), |at| &html[at..]);
        let re = regex::Regex::new(r"(?s)<tr[^>]*>.*?</tr>").expect("fixed row regex");
        Ok(re
            .find(section)
            .map_or(String::new(), |m| m.as_str().to_string()))
    }

    fn group_rows(
        &self,
        old_table: &Value,
        next_table: &Value,
        old_group: &Value,
        next_group: &Value,
    ) -> Result<Vec<String>, Error> {
        let mut rows = Vec::new();
        for step in align(children(old_group), children(next_group), compatible) {
            let rendered = match step.kind {
                Kind::Old => mark_row(
                    &self.row_html(old_table, old_group, step.old.expect("old"), true)?,
                    Kind::Old,
                ),
                Kind::New => mark_row(
                    &self.row_html(next_table, next_group, step.next.expect("new"), false)?,
                    Kind::New,
                ),
                Kind::Same => {
                    self.row_html(next_table, next_group, step.next.expect("same"), false)?
                }
                Kind::Pair => {
                    let old = step.old.expect("pair");
                    let next = step.next.expect("pair");
                    let before = self.row_html(old_table, old_group, old, true)?;
                    let after = self.row_html(next_table, next_group, next, false)?;
                    if children(old).len() == children(next).len() {
                        self.row(old, next, &before, &after)?
                    } else {
                        format!(
                            "{}\n{}",
                            mark_row(&before, Kind::Old),
                            mark_row(&after, Kind::New)
                        )
                    }
                }
            };
            rows.push(rendered);
        }
        Ok(rows)
    }

    fn row(&self, a: &Value, b: &Value, old_html: &str, html: &str) -> Result<String, Error> {
        let old_cells = children(a);
        let next_cells = children(b);
        let re = regex::Regex::new(r"(?s)<t[dh][^>]*>.*?</t[dh]>").expect("fixed regex");
        let old_parts = re
            .find_iter(old_html)
            .map(|m| m.as_str())
            .collect::<Vec<_>>();
        let next_parts = re.find_iter(html).map(|m| m.as_str()).collect::<Vec<_>>();
        if old_cells.len() != old_parts.len() || next_cells.len() != next_parts.len() {
            return Ok(html.to_string());
        }
        let mut cells = Vec::new();
        let (mut oi, mut ni) = (0, 0);
        for step in align(old_cells, next_cells, compatible) {
            let before = step.old.map_or("", |_| old_parts[oi]);
            let after = step.next.map_or("", |_| next_parts[ni]);
            oi += usize::from(step.old.is_some());
            ni += usize::from(step.next.is_some());
            match step.kind {
                Kind::Old => cells.push(mark_cell(before, Kind::Old)),
                Kind::New => cells.push(mark_cell(after, Kind::New)),
                Kind::Same => cells.push(after.to_string()),
                Kind::Pair => {
                    let left = children(step.old.expect("pair"))
                        .first()
                        .map_or(&[] as &[Value], children);
                    let right = children(step.next.expect("pair"))
                        .first()
                        .map_or(&[] as &[Value], children);
                    cells.push(with_inside(after, &self.inlines(left, right)?));
                }
            }
        }
        let (Some(first), Some(last)) = (re.find(html), re.find_iter(html).last()) else {
            return Ok(html.to_string());
        };
        Ok(format!(
            "{}{}{}",
            &html[..first.start()],
            cells.join("").as_str(),
            &html[last.end()..]
        ))
    }

    fn caption_diff(&self, html: &str, a: &Value, b: &Value) -> Result<String, Error> {
        let (Some(old), Some(next)) = (a.get("caption"), b.get("caption")) else {
            return Ok(html.to_string());
        };
        if equal(old, next) {
            return Ok(html.to_string());
        }
        let (Some(old_para), Some(next_para)) = (children(old).first(), children(next).first())
        else {
            return Ok(html.to_string());
        };
        let re =
            regex::Regex::new(r"(?s)<(?:caption|figcaption)[^>]*>.*?</(?:caption|figcaption)>")
                .expect("fixed caption regex");
        let Some(found) = re.find(html) else {
            return Ok(html.to_string());
        };
        let marked = with_inside(
            found.as_str(),
            &self.inlines(children(old_para), children(next_para))?,
        );
        Ok(format!(
            "{}{}{}",
            &html[..found.start()],
            marked,
            &html[found.end()..]
        ))
    }
}

fn set_li_value(html: &str, value: i64) -> String {
    let Some(open_end) = html.find('>') else {
        return html.to_string();
    };
    if !html.starts_with("<li") || html[..open_end].contains(" value=") {
        return html.to_string();
    }
    format!("<li value=\"{value}\"{}", &html[3..])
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
