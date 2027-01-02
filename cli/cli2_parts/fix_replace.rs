//! Writes the replacements of one pass into the source.
use super::{
    FENCE_TITLE, Finding, PLUS_ATTACH, Replacements, Span, fence_spans, line_spans, spans_of,
};
use std::cmp::Reverse;

pub(super) type Replaced = (String, Vec<Finding>, Vec<Span>, Option<Vec<Span>>);

/// The source with every replacement that meets no other, or `None` without one. Of two nested ones the outer goes first.
/// Two rules that report one range with different replacements leave it to the author.
pub(super) fn replaced(source: &str, replacements: &Replacements) -> Option<Replaced> {
    let mut changes: Vec<_> = replacements
        .iter()
        .filter(|(_, found)| found.iter().all(|other| other.text == found[0].text))
        .collect();
    changes.sort_by_key(|((start, end), _)| (*start, Reverse(*end)));
    let mut fixed = String::with_capacity(source.len());
    let mut at = 0;
    let mut findings = Vec::new();
    let (mut spans, mut lines) = (Vec::new(), Vec::new());
    let mut rewritten = false;
    for (&(start, end), found) in changes {
        let (Some(before), Some(own)) = (source.get(at..start), source.get(start..end)) else {
            continue;
        };
        let Some(replacement) = found.first() else {
            continue;
        };
        let own_spans = if replacement.finding.key.rule == FENCE_TITLE {
            fence_spans(start, own, &replacement.text)
        } else {
            spans_of(start, own, &replacement.text)
        };
        if replacement.finding.key.rule == PLUS_ATTACH {
            rewritten = true;
            lines.extend(line_spans(start, own, &replacement.text));
        } else {
            lines.extend(own_spans.iter().copied());
        }
        spans.extend(own_spans);
        fixed.push_str(before);
        fixed.push_str(&replacement.text);
        findings.push(replacement.finding.clone());
        at = end;
    }
    fixed.push_str(source.get(at..).unwrap_or_default());
    (!findings.is_empty()).then_some((fixed, findings, spans, rewritten.then_some(lines)))
}
