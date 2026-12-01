//! A leading Djot YAML envelope is source metadata, not a thematic break.

/// Mask the envelope while retaining every byte offset for the Djot parser.
pub(super) fn extract(input: &str) -> Option<(String, String)> {
    let start = usize::from(input.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    let (opener, mut at) = line(input, start)?;
    let typed = yaml_opener(opener)?;
    let mut lines = Vec::new();
    let mut close_end = None;
    while let Some((content, next)) = line(input, at) {
        if content.trim_end_matches([' ', '\t']) == "---" {
            close_end = Some(next);
            break;
        }
        lines.push(content);
        at = next;
    }
    let end = close_end?;
    if !accepted_body(&lines, typed) {
        return None;
    }
    let value = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    Some((mask_prefix(input, end)?, value))
}

fn yaml_opener(opener: &str) -> Option<bool> {
    let suffix = opener.strip_prefix("---")?;
    if suffix.trim_matches([' ', '\t']).is_empty() {
        return Some(false);
    }
    if !suffix.starts_with([' ', '\t']) {
        return None;
    }
    suffix
        .trim_matches([' ', '\t'])
        .eq_ignore_ascii_case("yaml")
        .then_some(true)
}

fn accepted_body(lines: &[&str], typed: bool) -> bool {
    if typed {
        return true;
    }
    let first = lines
        .iter()
        .find(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .map(|line| line.trim_start());
    first.map_or_else(
        || lines.iter().any(|line| line.trim_start().starts_with('#')),
        |line| (!line.starts_with(':') && super::yaml_mapping_shape(line)) || yaml_collection(line),
    )
}

fn mask_prefix(input: &str, end: usize) -> Option<String> {
    let mut masked = input.as_bytes().to_vec();
    for byte in masked.get_mut(..end)? {
        if !matches!(*byte, b'\r' | b'\n') {
            *byte = b' ';
        }
    }
    String::from_utf8(masked).ok()
}

/// A source line and the byte after its line ending, including a final line without one.
fn line(input: &str, at: usize) -> Option<(&str, usize)> {
    let rest = input.get(at..)?;
    if rest.is_empty() {
        return None;
    }
    let end = rest.find(['\r', '\n']).map_or(input.len(), |n| at + n);
    let next = if input[end..].starts_with("\r\n") {
        end + 2
    } else if end < input.len() {
        end + 1
    } else {
        end
    };
    Some((&input[at..end], next))
}

fn yaml_collection(line: &str) -> bool {
    let line = line.trim_end_matches([' ', '\t']);
    if line == "-"
        || line == "?"
        || line.starts_with("- ")
        || line.starts_with("-\t")
        || line.starts_with("? ")
        || line.starts_with("?\t")
    {
        return true;
    }
    let closer = if line.starts_with('{') {
        '}'
    } else if line.starts_with('[') {
        ']'
    } else {
        return false;
    };
    let Some(end) = line.rfind(closer) else {
        return false;
    };
    let Some(inner) = line.get(1..end) else {
        return false;
    };
    (closer == ']' || inner.is_empty() || inner.contains(':'))
        && line.get(end + 1..).is_some_and(|tail| {
            let tail = tail.trim_start_matches([' ', '\t']);
            tail.is_empty() || tail.starts_with('#')
        })
}
