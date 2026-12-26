//! Source edits for former semantic inline-extension spellings.

use super::fix_map::Span;
use crate::view::V;
use std::collections::HashMap;

struct Edit {
    start: usize,
    end: usize,
    text: String,
}

struct Plan {
    edits: Vec<Edit>,
    count: usize,
}

impl Plan {
    fn new() -> Self {
        Self {
            edits: Vec::new(),
            count: 0,
        }
    }

    fn push(&mut self, start: usize, end: usize, text: impl Into<String>) {
        self.edits.push(Edit {
            start,
            end,
            text: text.into(),
        });
    }
}

/// The fixed source, the number of fixes and the edits.
pub(super) struct Fixed {
    pub(super) source: String,
    pub(super) count: usize,
    pub(super) spans: Vec<Span>,
}

pub(super) fn apply(source: &str, ranges: &[(usize, usize)]) -> Option<Fixed> {
    if ranges.is_empty() {
        return None;
    }
    let wanted: HashMap<usize, usize> = ranges.iter().copied().collect();
    let (plan, _) = crate::with_lint_tree(
        source,
        &crate::RenderOptions::default(),
        &crate::RenderOptions::default(),
        true,
        |tree, _| plan(source, tree, &wanted),
    );
    let mut plan = plan?;
    if plan.count == 0 {
        return None;
    }
    plan.edits.sort_by_key(|edit| std::cmp::Reverse(edit.start));
    let spans = plan
        .edits
        .iter()
        .map(|edit| (edit.start, edit.end, edit.text.len()))
        .collect();
    let mut output = source.to_string();
    for edit in plan.edits {
        output.replace_range(edit.start..edit.end, &edit.text);
    }
    Some(Fixed {
        source: output,
        count: plan.count,
        spans,
    })
}

fn plan(source: &str, tree: Option<V<'_>>, wanted: &HashMap<usize, usize>) -> Option<Plan> {
    let mut pending = vec![(tree?, false, None)];
    let mut result = Plan::new();
    while let Some((node, withheld, superscript_start)) = pending.pop() {
        let unresolved = withheld || unresolved_reference(node);
        let mut block_children = unresolved;
        if !unresolved {
            escape_adjacent_brackets(source, node, wanted, &mut result);
        }
        if node.ty().as_str() == Some("inline_extension") {
            let first_footnote = starts_with_footnote(node);
            block_children |= first_footnote;
            if !unresolved && !first_footnote {
                plan_form(source, node, wanted, superscript_start, &mut result);
            }
        }
        if let Some(children) = node.at("children").as_array() {
            let parent_superscript = (node.ty().as_str() == Some("superscript"))
                .then(|| node.offsets().map(|(start, _)| start))
                .flatten();
            pending.extend(
                children
                    .into_iter()
                    .map(|child| (child, block_children, parent_superscript)),
            );
        }
        for slot in ["title", "caption"] {
            let value = node.at(slot);
            if let Some(children) = value.as_array() {
                pending.extend(
                    children
                        .into_iter()
                        .map(|child| (child, block_children, None)),
                );
            } else if value.ty().as_str().is_some() {
                pending.push((value, block_children, None));
            }
        }
    }
    Some(result)
}

fn unresolved_reference(node: V<'_>) -> bool {
    node.ty().as_str() == Some("link")
        && node.at("refForm").as_str().is_some()
        && node.at("href").as_str().is_none()
}

fn starts_with_footnote(node: V<'_>) -> bool {
    let Some((start, _)) = node.offsets() else {
        return false;
    };
    let Some(name) = node.at("name").as_str() else {
        return false;
    };
    node.at("children")
        .as_array()
        .and_then(crate::view::Arr::first)
        .is_some_and(|first| {
            first.ty().as_str() == Some("inline_footnote")
                && first
                    .offsets()
                    .is_some_and(|(at, _)| at == start + name.len() + 2)
        })
}

fn plan_form(
    source: &str,
    node: V<'_>,
    wanted: &HashMap<usize, usize>,
    superscript_start: Option<usize>,
    plan: &mut Plan,
) {
    let Some((start, node_end)) = node.offsets() else {
        return;
    };
    let Some(&end) = wanted.get(&start) else {
        return;
    };
    let Some(name) = node.at("name").as_str() else {
        return;
    };
    let open_end = start + name.len() + 2;
    if end <= open_end || source.as_bytes().get(end - 1) != Some(&b']') {
        return;
    }
    let opener = if source.as_bytes().get(open_end) == Some(&b'^') {
        "[\\"
    } else {
        "["
    };
    plan.push(start, open_end, opener);
    plan.push(end - 1, end, format!("]{{{name}}}"));
    if bare_caret_before(source, start)
        && superscript_start.is_none_or(|parent_start| parent_start + 2 != start)
    {
        plan.push(start - 1, start - 1, "\\");
    }
    semantic_attribute_edits(source, end, node_end, plan);
    plan.count += 1;
}

fn bare_caret_before(source: &str, start: usize) -> bool {
    if start == 0 || source.as_bytes().get(start - 1) != Some(&b'^') {
        return false;
    }
    let mut before = start - 1;
    while before > 0 && source.as_bytes()[before - 1] == b'\\' {
        before -= 1;
    }
    (start - 1 - before).is_multiple_of(2)
}

fn semantic_attribute_edits(source: &str, mut at: usize, limit: usize, plan: &mut Plan) {
    while at < limit && source.as_bytes().get(at) == Some(&b'{') {
        if source[at..].starts_with("{}") {
            escape_empty_boundary(source, at, limit, plan);
            break;
        }
        let Some((_, end)) = crate::attr::parse_block(source, at) else {
            if let Some(end) = blank_attribute_end(source, at) {
                at = end;
                continue;
            }
            break;
        };
        if end > limit {
            break;
        }
        attribute_keys(source, at + 1, end - 1, plan);
        at = end;
    }
}

fn blank_attribute_end(source: &str, at: usize) -> Option<usize> {
    let tail = source.as_bytes().get(at..)?;
    if tail.first() != Some(&b'{') {
        return None;
    }
    let count = tail[1..]
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    (count > 0 && tail.get(count + 1) == Some(&b'}')).then_some(at + count + 2)
}

fn escape_empty_boundary(source: &str, mut at: usize, limit: usize, plan: &mut Plan) {
    plan.push(at, at, "\\");
    at += 2;
    while at < limit && source.as_bytes().get(at) == Some(&b'{') {
        plan.push(at, at, "\\");
        if source[at..].starts_with("{}") {
            at += 2;
        } else if let Some((_, end)) = crate::attr::parse_block(source, at) {
            at = end;
        } else if let Some(end) = blank_attribute_end(source, at) {
            at = end;
        } else {
            break;
        }
    }
}

fn attribute_keys(source: &str, mut at: usize, end: usize, plan: &mut Plan) {
    let bytes = source.as_bytes();
    while at < end {
        while bytes.get(at) == Some(&b' ') {
            at += 1;
        }
        if at >= end {
            break;
        }
        if matches!(bytes[at], b'#' | b'.' | b':') {
            at = skip_token(bytes, at, end);
            continue;
        }
        let key_end = skip_name(bytes, at, end);
        if let Some(key) = source.get(at..key_end).filter(|key| semantic_key(key)) {
            plan.push(at, key_end, key.to_ascii_uppercase());
        }
        at = skip_value(bytes, key_end, end);
    }
}

fn semantic_key(key: &str) -> bool {
    matches!(
        key,
        "abbr" | "time" | "kbd" | "samp" | "var" | "cite" | "dfn" | "q"
    )
}

fn skip_name(bytes: &[u8], mut at: usize, end: usize) -> usize {
    while at < end && crate::attr::name_char(bytes[at]) {
        at += 1;
    }
    at
}

fn skip_token(bytes: &[u8], mut at: usize, end: usize) -> usize {
    while at < end && bytes[at] != b' ' {
        at += 1;
    }
    at
}

fn skip_value(bytes: &[u8], at: usize, end: usize) -> usize {
    if bytes.get(at) != Some(&b'=') {
        return at;
    }
    let value = at + 1;
    let Some(&quote) = bytes.get(value) else {
        return value;
    };
    if !matches!(quote, b'\'' | b'"') {
        return skip_token(bytes, value, end);
    }
    let mut cursor = value + 1;
    while cursor < end {
        match bytes[cursor] {
            b'\\' => cursor += 2,
            byte if byte == quote => return cursor + 1,
            _ => cursor += 1,
        }
    }
    end
}

fn escape_adjacent_brackets(
    source: &str,
    node: V<'_>,
    wanted: &HashMap<usize, usize>,
    plan: &mut Plan,
) {
    let Some(children) = node.at("children").as_array() else {
        return;
    };
    let children: Vec<_> = children.into_iter().collect();
    for pair in children.windows(2) {
        let [text, next] = pair else { continue };
        if text.ty().as_str() != Some("text") || next.ty().as_str() != Some("inline_extension") {
            continue;
        }
        let (Some((start, end)), Some((next_start, _))) = (text.offsets(), next.offsets()) else {
            continue;
        };
        if end != next_start
            || source.as_bytes().get(end - 1) != Some(&b']')
            || !wanted.contains_key(&next_start)
            || starts_with_footnote(*next)
        {
            continue;
        }
        for at in start..end {
            if matches!(source.as_bytes()[at], b'[' | b']') && unescaped(source.as_bytes(), at) {
                plan.push(at, at, "\\");
            }
        }
    }
}

fn unescaped(bytes: &[u8], at: usize) -> bool {
    let mut before = at;
    while before > 0 && bytes[before - 1] == b'\\' {
        before -= 1;
    }
    (at - before).is_multiple_of(2)
}
