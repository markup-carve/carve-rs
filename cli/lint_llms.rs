//! C2-T-062: a bounded, rule-oriented summary of retained lint entries.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Clone)]
pub(super) struct Finding {
    pub code: String,
    pub line: usize,
    pub column: usize,
    pub file: Option<String>,
}

#[derive(Deserialize)]
struct Catalog {
    rules: Vec<Rule>,
}

#[derive(Deserialize)]
struct Rule {
    id: String,
    #[serde(default)]
    clauses: Vec<String>,
    #[serde(default)]
    messages: Vec<Message>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Message {
    Plain(String),
    Conditional { text: String },
}

impl Message {
    fn text(&self) -> &str {
        match self {
            Self::Plain(text) | Self::Conditional { text } => text,
        }
    }
}

fn catalog() -> BTreeMap<String, Rule> {
    serde_json::from_str::<Catalog>(include_str!(concat!(env!("OUT_DIR"), "/lint-rules.json")))
        .map_or_else(
            |_| BTreeMap::new(),
            |data| {
                data.rules
                    .into_iter()
                    .map(|rule| (rule.id.clone(), rule))
                    .collect()
            },
        )
}

fn guidance() -> BTreeMap<String, String> {
    serde_json::from_str(include_str!("lint-guidance.json")).unwrap_or_default()
}

fn action(segment: &str) -> bool {
    let first = segment.split_whitespace().next().unwrap_or("");
    matches!(
        first.to_ascii_lowercase().as_str(),
        "use"
            | "change"
            | "add"
            | "remove"
            | "link"
            | "check"
            | "give"
            | "write"
            | "close"
            | "escape"
            | "replace"
            | "rename"
            | "move"
            | "make"
            | "set"
            | "mark"
            | "wrap"
            | "enable"
            | "disable"
            | "open"
            | "delete"
            | "quote"
            | "separate"
            | "indent"
            | "correct"
            | "specify"
            | "choose"
    )
}

fn shorten(text: &str, limit: usize, first: usize, last: usize, join: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_string();
    }
    format!(
        "{}{}{}",
        chars[..first].iter().collect::<String>(),
        join,
        chars[chars.len() - last..].iter().collect::<String>()
    )
}

fn fallback_guidance(message: &str, code: &str) -> String {
    let mut selected = None;
    let mut start = 0;
    let mut chars = message.char_indices().peekable();
    while let Some((at, ch)) = chars.next() {
        if matches!(ch, '.' | ';') && chars.peek().is_some_and(|(_, next)| next.is_whitespace()) {
            let segment = message[start..at].trim();
            if action(segment) {
                selected = Some(segment);
            }
            start = at + ch.len_utf8();
        }
    }
    let tail = message[start..].trim();
    if action(tail) {
        selected = Some(tail);
    }
    let line = selected
        .filter(|segment| !segment.contains("${"))
        .map_or_else(
            || format!("Check {code} at the listed positions against its clause."),
            |segment| segment.split_whitespace().collect::<Vec<_>>().join(" "),
        );
    shorten(&line, 160, 76, 76, " ... ")
}

fn escaped_char(ch: char) -> String {
    match ch {
        '\\' => "\\\\".into(),
        '\n' => "\\n".into(),
        '\r' => "\\r".into(),
        '\t' => "\\t".into(),
        ch if matches!(ch as u32, 0..=0x1f | 0x7f..=0x9f | 0x61c | 0x200e..=0x200f | 0x2028..=0x202e | 0x2066..=0x2069) =>
        {
            format!("\\u{:04X}", ch as u32)
        }
        ch => ch.to_string(),
    }
}

fn short_path(path: &str) -> String {
    let escaped: String = path.chars().map(escaped_char).collect();
    shorten(&escaped, 80, 25, 50, "...")
}

fn row(
    code: &str,
    entries: &[&Finding],
    rule: Option<&Rule>,
    guidance: &BTreeMap<String, String>,
) -> String {
    let clauses = rule.filter(|rule| !rule.clauses.is_empty()).map_or_else(
        || "clause unavailable".to_string(),
        |rule| rule.clauses.join(", "),
    );
    let fix = guidance.get(code).cloned().unwrap_or_else(|| {
        fallback_guidance(
            rule.and_then(|rule| rule.messages.first())
                .map_or("", Message::text),
            code,
        )
    });
    let positions = entries
        .iter()
        .take(8)
        .map(|entry| {
            let file = entry
                .file
                .as_deref()
                .map_or_else(String::new, |path| format!("{}:", short_path(path)));
            format!("{file}{}:{}", entry.line, entry.column)
        })
        .collect::<Vec<_>>()
        .join(", ");
    let extra = if entries.len() > 8 {
        format!(", +{} more", entries.len() - 8)
    } else {
        String::new()
    };
    format!(
        "{code} ({}) [{clauses}]\n  Fix: {fix}\n  At: {positions}{extra}",
        entries.len()
    )
}

pub(super) fn summary(findings: &[Finding]) -> String {
    if findings.is_empty() {
        return "No lint findings.".into();
    }
    let mut grouped: BTreeMap<&str, Vec<&Finding>> = BTreeMap::new();
    for finding in findings {
        grouped.entry(&finding.code).or_default().push(finding);
    }
    let rules = catalog();
    let remedies = guidance();
    let mut output = format!(
        "{} lint finding{} across {} rule{}.",
        findings.len(),
        if findings.len() == 1 { "" } else { "s" },
        grouped.len(),
        if grouped.len() == 1 { "" } else { "s" },
    );
    let mut shown = 0;
    for (code, entries) in &grouped {
        let next = row(code, entries, rules.get(*code), &remedies);
        if shown == 20 || output.len() + 1 + next.len() > 3900 {
            break;
        }
        output.push('\n');
        output.push_str(&next);
        shown += 1;
    }
    if shown < grouped.len() {
        write!(
            &mut output,
            "\nTruncated: {} rules omitted.",
            grouped.len() - shown
        )
        .expect("String writes cannot fail");
    }
    output
}
