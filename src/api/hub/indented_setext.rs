//! Reopen GFM block boundaries that comrak folds into a setext heading after definitions.

pub(super) struct Rewritten {
    pub(super) text: String,
    lines: Vec<usize>,
}

impl Rewritten {
    pub(super) fn original_line(&self, line: usize) -> usize {
        self.lines
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(line)
    }
}

pub(super) fn quote_content(mut line: &str) -> (&str, &str) {
    let original = line;
    loop {
        let trimmed = line.trim_start_matches(' ');
        let Some(after) = trimmed.strip_prefix('>') else {
            break;
        };
        line = after.strip_prefix(' ').unwrap_or(after);
    }
    (&original[..original.len() - line.len()], line)
}

fn indent(line: &str) -> usize {
    quote_content(line)
        .1
        .bytes()
        .take_while(|&byte| matches!(byte, b' ' | b'\t'))
        .fold(0, |col, byte| {
            if byte == b'\t' {
                col + 4 - col % 4
            } else {
                col + 1
            }
        })
}

fn thematic_hyphens(line: &str) -> bool {
    let text = quote_content(line).1.trim();
    text.len() >= 3 && text.bytes().all(|byte| byte == b'-')
}

pub(super) fn rewrite(input: &str) -> Option<Rewritten> {
    if !input.contains("]:") || !input.contains("---") {
        return None;
    }
    let lines: Vec<_> = input.split_inclusive('\n').collect();
    let mut output = String::with_capacity(input.len());
    let mut mapped = Vec::with_capacity(lines.len());
    let mut definition = false;
    let mut code_run = false;
    let mut changed = false;
    for (index, line) in lines.iter().enumerate() {
        let next = lines.get(index + 1).copied().unwrap_or_default();
        if code_run && indent(line) < 4 && !line.trim().is_empty() {
            output.push_str(quote_content(line).0);
            output.push('\n');
            mapped.push(index);
            changed = true;
            code_run = false;
        }
        output.push_str(line);
        mapped.push(index + 1);
        definition |= line.contains("]:");
        if definition && thematic_hyphens(line) && indent(next) >= 4 {
            output.push_str(quote_content(next).0);
            output.push('\n');
            mapped.push(index + 1);
            changed = true;
            code_run = true;
        }
    }
    changed.then_some(Rewritten {
        text: output,
        lines: mapped,
    })
}
