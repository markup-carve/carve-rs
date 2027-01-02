//! C2-W-075: the content of a collapsed reference or image, spelled so that it folds to the key.

use super::{IN_CELL, NodeKind, V, Writer, children, id, kind, s};
use crate::hash::AddrMap;
use crate::write::check::Chunk;
use crate::write::node::lists_equal;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;

/// The spelling each content or alt text of a collapsed reference took, by node: every write of a nested reference asks again
/// for each reference around it. Derived from the node and the content alone.
#[derive(Clone, Default)]
pub struct CollapsedForms {
    /// Each content with the candidate that replaced it, `None` where the content stands.
    by_node: AddrMap<usize, Vec<(String, Option<String>)>>,
    chars: usize,
}

impl CollapsedForms {
    fn get(&self, node: usize, content: &str) -> Option<&Option<String>> {
        let known = self.by_node.get(&node)?;
        known.iter().find(|(c, _)| c == content).map(|(_, f)| f)
    }

    fn keep(&mut self, node: usize, content: &str, form: Option<&String>) {
        let retained = content.len() + form.map_or(0, String::len);
        if retained > MAX_COLLAPSED_FORM_CHARS {
            return;
        }
        if self.chars.saturating_add(retained) > MAX_COLLAPSED_FORM_CHARS {
            // The earlier rounds fill it, and the later ones ask for their own spellings.
            self.by_node.clear();
            self.chars = 0;
        }
        self.chars += retained;
        let entry = (content.to_string(), form.cloned());
        self.by_node.entry(node).or_default().push(entry);
    }
}

/// Bounds the kept spellings, which start over where it is reached.
const MAX_COLLAPSED_FORM_CHARS: usize = 1 << 22;

/// C2-W-075: the content of a collapsed reference folds to its key (C2-I-079).
pub(in crate::write) fn collapsed_content(
    w: &mut Writer<'_>,
    node: V<'_>,
    content: String,
    flags: u32,
) -> String {
    let Some(key) = s(node, "key") else {
        return content;
    };
    if s(node, "refForm") != Some("collapsed") || flags & IN_CELL != 0 {
        return content;
    }
    if let Cow::Owned(unsigned) = w.pair_forms.unsigned(&content) {
        let form = collapsed_content(w, node, unsigned.clone(), flags);
        return if form == unsigned { content } else { form };
    }
    if let Some(known) = w.collapsed_forms.get(id(node), &content) {
        return known.clone().unwrap_or(content);
    }
    let form = collapsed_form(w, node, &content, key);
    w.collapsed_forms.keep(id(node), &content, form.as_ref());
    form.unwrap_or(content)
}

/// The candidate that replaces `content`, `None` where it folds to the key or no candidate reads back.
fn collapsed_form(w: &mut Writer<'_>, node: V<'_>, content: &str, key: &str) -> Option<String> {
    #[cfg(test)]
    crate::write::FOLDED_CHARS.with(|c| c.set(c.get() + content.len()));
    if folds_to(content, key) {
        return None;
    }
    [escaped_like(content, key), Some(key.to_string())]
        .into_iter()
        .flatten()
        .find(|candidate| reads_as_collapsed(w, node, candidate, key))
}

/// Parsed candidates by key and source.
#[derive(Clone, Default)]
pub struct CollapsedCandidates {
    pub by_key: HashMap<String, HashMap<String, Option<Value>>>,
    /// The candidate and key characters retained in `by_key`.
    chars: usize,
    /// The characters and parses of the kept candidates, which no later group draws again (C2-W-133).
    pub work: (usize, usize),
}

/// Bounds the parsed candidate cache; a larger or later candidate is still parsed normally.
const MAX_COLLAPSED_CANDIDATE_CHARS: usize = 1 << 18;

/// Whether `candidate` reads as the reference `node`. An answer taken again parses nothing, so it draws nothing on
/// the budget of C2-W-133.
fn reads_as_collapsed(w: &mut Writer<'_>, node: V<'_>, candidate: &str, key: &str) -> bool {
    let known = w
        .collapsed_reads
        .get(&id(node))
        .and_then(|asked| asked.iter().find(|(c, _)| c == candidate));
    if let Some(&(_, reads)) = known {
        return reads;
    }
    let cached = w
        .collapsed_candidates
        .by_key
        .get(key)
        .and_then(|by_source| by_source.get(candidate));
    let reads = if let Some(parsed) = cached {
        parsed
            .as_ref()
            .is_some_and(|link| lists_equal(children(V::Json(link)), children(node)))
    } else {
        let text = format!("[{candidate}][]\n");
        let keys = std::iter::once(key.to_string()).collect();
        let chunk = Chunk::new(text);
        let before = (w.work_chars, w.parses);
        let parsed = children(chunk.parse_keys(w, Some(&keys)))
            .single()
            .and_then(|p| children(p).single())
            .filter(|link| kind(*link) == NodeKind::Link && s(*link, "key") == Some(key));
        let reads = parsed.is_some_and(|link| lists_equal(children(link), children(node)));
        let retained = candidate.len().saturating_add(key.len());
        if w.collapsed_candidates.chars.saturating_add(retained) <= MAX_COLLAPSED_CANDIDATE_CHARS {
            w.collapsed_candidates.chars += retained;
            w.collapsed_candidates.work.0 += w.work_chars - before.0;
            w.collapsed_candidates.work.1 += w.parses - before.1;
            w.collapsed_candidates
                .by_key
                .entry(key.to_string())
                .or_default()
                .insert(candidate.to_string(), parsed.map(V::to_value));
        }
        reads
    };
    w.collapsed_reads
        .entry(id(node))
        .or_default()
        .push((candidate.to_string(), reads));
    reads
}

/// `crate::chars::fold_label(text) == key`, stopping at the first word that differs: the content of a link can run
/// to the whole paragraph.
fn folds_to(text: &str, key: &str) -> bool {
    let (mut text, mut key) = (text.as_bytes(), key.as_bytes());
    let mut started = false;
    loop {
        let blank = text.iter().take_while(|&&b| is_label_space(b)).count();
        text = text.get(blank..).unwrap_or_default();
        if text.is_empty() {
            return key.is_empty();
        }
        if started {
            let Some(rest) = key.strip_prefix(b" ") else {
                return false;
            };
            key = rest;
        }
        started = true;
        let end = memchr::memchr3(b' ', b'\t', b'\n', text).unwrap_or(text.len());
        let (word, behind) = text.split_at(end);
        let Some(rest) = key.strip_prefix(word) else {
            return false;
        };
        (text, key) = (behind, rest);
    }
}

pub(super) fn is_label_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n')
}

/// C2-I-001, C2-I-079: the content with the escapes the key holds, or `None`.
fn escaped_like(content: &str, key: &str) -> Option<String> {
    let c = content.as_bytes();
    let k = key.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(c.len());
    let (mut at, mut ki) = (0usize, 0usize);
    while let Some(&ch) = c.get(at) {
        (at, ki) = if is_label_space(ch) {
            label_space_run(c, k, at, ki, &mut out)?
        } else {
            label_char(c, k, at, ki, &mut out)?
        };
    }
    let out = String::from_utf8(out).ok()?;
    (ki == k.len() && folds_to(&out, key)).then_some(out)
}

fn label_space_run(
    c: &[u8],
    k: &[u8],
    at: usize,
    ki: usize,
    out: &mut Vec<u8>,
) -> Option<(usize, usize)> {
    let mut end = at;
    while c.get(end).is_some_and(|&b| is_label_space(b)) {
        end += 1;
    }
    out.extend_from_slice(c.get(at..end)?);
    let skip = ki > 0 && end < c.len() && k.get(ki) == Some(&b' ');
    Some((end, ki + usize::from(skip)))
}

fn label_char(
    c: &[u8],
    k: &[u8],
    at: usize,
    ki: usize,
    out: &mut Vec<u8>,
) -> Option<(usize, usize)> {
    let ch = *c.get(at)?;
    let next = c.get(at + 1).copied();
    if ch == b'\\'
        && next.is_some_and(|n| n != b'\\' && n.is_ascii_punctuation() && k.get(ki) == Some(&n))
    {
        out.push(next.unwrap_or(b' '));
        return Some((at + 2, ki + 1));
    }
    let escape = k.get(ki) == Some(&b'\\')
        && k.get(ki + 1) == Some(&ch)
        && ch != b'\\'
        && ch.is_ascii_punctuation();
    if !escape && k.get(ki) != Some(&ch) {
        return None;
    }
    if escape {
        out.push(b'\\');
    }
    out.push(ch);
    Some((at + 1, ki + if escape { 2 } else { 1 }))
}

pub(super) fn collapsed_alt(w: &mut Writer<'_>, node: V<'_>, alt: String) -> String {
    let Some(key) = s(node, "key") else {
        return alt;
    };
    if s(node, "refForm") != Some("collapsed") || folds_to(&alt, key) {
        return alt;
    }
    if let Some(known) = w.collapsed_forms.get(id(node), &alt) {
        return known.clone().unwrap_or(alt);
    }
    let keys = std::iter::once(key.to_string()).collect();
    // The key folds the spaces of the alt text away, so the alt text with the escapes of the key comes first.
    let form = [escaped_like(&alt, key), Some(key.to_string())]
        .into_iter()
        .flatten()
        .find(|candidate| {
            let chunk = Chunk::new(format!("![{candidate}][]\n"));
            children(chunk.parse_keys(w, Some(&keys)))
                .single()
                .and_then(|p| children(p).single())
                .is_some_and(|img| {
                    kind(img) == NodeKind::Image
                        && s(img, "key") == Some(key)
                        && s(img, "alt") == Some(s(node, "alt").unwrap_or(""))
                })
        });
    w.collapsed_forms.keep(id(node), &alt, form.as_ref());
    form.unwrap_or(alt)
}

#[cfg(test)]
mod tests {
    use super::folds_to;
    use crate::chars::fold_label;

    #[test]
    fn folds_to_agrees_with_fold_label() {
        let texts = [
            "",
            " ",
            "a",
            " a",
            "a ",
            "a  b",
            "a\tb",
            "a\n b",
            "  a \n\t b  ",
            "ä b",
            "a\u{a0}b",
            "ab",
            "a b c",
        ];
        for text in texts {
            for key in texts {
                assert_eq!(
                    folds_to(text, key),
                    fold_label(text) == key,
                    "{text:?} {key:?}"
                );
            }
        }
    }
}
