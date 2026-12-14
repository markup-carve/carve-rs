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
        if line.len() - trimmed.len() > 3 {
            break;
        }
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

fn literal_lines(input: &str) -> Vec<bool> {
    use comrak::nodes::NodeValue;
    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, input, &comrak::Options::default());
    let mut literal = vec![false; input.lines().count()];
    for node in root.descendants() {
        let data = node.data.borrow();
        if matches!(
            data.value,
            NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_)
        ) {
            for line in data.sourcepos.start.line..=data.sourcepos.end.line {
                if let Some(slot) = literal.get_mut(line.saturating_sub(1)) {
                    *slot = true;
                }
            }
        }
    }
    literal
}

pub(super) fn rewrite(input: &str) -> Option<Rewritten> {
    if !input.contains("]:") || !input.contains("---") {
        return None;
    }
    let lines: Vec<_> = input.split_inclusive('\n').collect();
    if !lines.windows(2).any(
        |pair| matches!(pair, [first, second] if thematic_hyphens(first) && indent(second) >= 4),
    ) {
        return None;
    }
    let literal = literal_lines(input);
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
        definition |= !literal.get(index).copied().unwrap_or_default() && line.contains("]:");
        if definition
            && !literal.get(index).copied().unwrap_or_default()
            && thematic_hyphens(line)
            && indent(next) >= 4
        {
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
