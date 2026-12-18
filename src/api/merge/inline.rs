use super::Value;

use crate::{ast::NodeKind, view::JsonTree};

pub(super) fn plain_inline<T: JsonTree>(nodes: &[T]) -> Option<String> {
    let mut text = String::new();
    for node in nodes {
        let fields = node.entries()?.count();
        match super::anchors::kind(node) {
            NodeKind::Text if fields == 2 => text.push_str(node.field("value")?.string()?),
            NodeKind::SoftBreak if fields == 1 => text.push('\n'),
            _ => return None,
        }
    }
    Some(text)
}

struct TextChange {
    start: usize,
    end: usize,
    replacement: Vec<char>,
}

fn text_change(base: &[char], side: &[char]) -> TextChange {
    let start = base.iter().zip(side).take_while(|(a, b)| a == b).count();
    let tail = base
        .get(start..)
        .unwrap_or_default()
        .iter()
        .rev()
        .zip(side.get(start..).unwrap_or_default().iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    TextChange {
        start,
        end: base.len() - tail,
        replacement: side
            .get(start..side.len() - tail)
            .unwrap_or_default()
            .to_vec(),
    }
}

pub(super) fn merge_inline_text(base: &str, ours: &str, theirs: &str) -> Option<String> {
    let base: Vec<_> = base.chars().collect();
    let ours: Vec<_> = ours.chars().collect();
    let theirs: Vec<_> = theirs.chars().collect();
    let first = text_change(&base, &ours);
    let second = text_change(&base, &theirs);
    let mut merged = base;
    if first.start == second.start
        && first.end == second.end
        && first.replacement == second.replacement
    {
        merged.splice(first.start..first.end, first.replacement);
    } else if first.start == first.end && second.start == second.end && first.start == second.start
    {
        merged.splice(
            first.start..first.end,
            first.replacement.into_iter().chain(second.replacement),
        );
    } else if first.end <= second.start {
        merged.splice(second.start..second.end, second.replacement);
        merged.splice(first.start..first.end, first.replacement);
    } else if second.end <= first.start {
        merged.splice(first.start..first.end, first.replacement);
        merged.splice(second.start..second.end, second.replacement);
    } else {
        return None;
    }
    Some(merged.into_iter().collect())
}

pub(super) fn inline_nodes(text: &str) -> Value {
    let mut nodes = Vec::new();
    for (index, part) in text.split('\n').enumerate() {
        if index > 0 {
            nodes.push(serde_json::json!({"type":"soft_break"}));
        }
        if !part.is_empty() {
            nodes.push(serde_json::json!({"type":"text", "value":part}));
        }
    }
    Value::Array(nodes)
}
