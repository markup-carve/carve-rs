//! The blank lines of written Markdown, which stay as they are inside a fence.

/// The byte length of a list marker and the blanks after it (`[-+*]` or one
/// to nine digits and `.` or `)`, then at least one space or tab).
fn fence_list_prefix(content: &str) -> Option<usize> {
    let bytes = content.as_bytes();
    let marker = match bytes.first()? {
        b'-' | b'+' | b'*' => 1,
        _ => {
            let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            if !(1..=9).contains(&digits) || !matches!(bytes.get(digits), Some(b'.' | b')')) {
                return None;
            }
            digits + 1
        }
    };
    let blanks = bytes
        .iter()
        .skip(marker)
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    (blanks > 0).then_some(marker + blanks)
}

fn advance_column(mut column: usize, prefix: &str) -> usize {
    for byte in prefix.bytes() {
        column = if byte == b'\t' {
            (column / 4 + 1) * 4
        } else {
            column + 1
        };
    }
    column
}

fn fence_line(line: &str, allow_list: bool) -> Option<(char, usize, bool, usize, usize)> {
    let mut content = line;
    let mut quotes = 0;
    let mut column = 0;
    loop {
        let trimmed = content.trim_start_matches([' ', '\t']);
        column = advance_column(column, &content[..content.len() - trimmed.len()]);
        content = trimmed;
        if let Some(rest) = content.strip_prefix('>') {
            quotes += 1;
            column += 1;
            content = rest;
        } else if allow_list && let Some(end) = fence_list_prefix(content) {
            column = advance_column(column, &content[..end]);
            content = &content[end..];
        } else {
            break;
        }
    }
    let marker = content.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let count = content.chars().take_while(|c| *c == marker).count();
    (count >= 3).then(|| {
        (
            marker,
            count,
            content[count..].trim().is_empty(),
            quotes,
            column,
        )
    })
}

pub(super) fn collapse_blank_lines(text: &str) -> String {
    if !text.contains("\n\n\n") {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut run = 0;
    let mut open: Option<(char, usize, usize, usize)> = None;
    for line in text.split_inclusive('\n') {
        let candidate = line.trim_end_matches('\n');
        if let Some((marker, width, quotes, max_column)) = open {
            if let Some((found, count, empty_tail, depth, column)) = fence_line(candidate, false)
                && found == marker
                && count >= width
                && empty_tail
                && depth == quotes
                && column <= max_column
            {
                open = None;
            }
        } else if let Some((marker, width, _, quotes, column)) = fence_line(candidate, true) {
            open = Some((marker, width, quotes, column + 3));
        }
        for c in line.chars() {
            if c == '\n' {
                run += 1;
                if run > 2 && open.is_none() {
                    continue;
                }
            } else {
                run = 0;
            }
            out.push(c);
        }
    }
    out
}
