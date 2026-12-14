//! Map a written leaf's content lines back to positions in the parsed source.

/// Each line of the written `content` of a paragraph behind the prefix its line of `source` holds, from the
/// paragraph's `start`: (content offset, source offset). `None` where a line is not there.
pub(super) fn content_lines(
    source: &str,
    start: usize,
    content: &str,
) -> Option<Vec<(usize, usize)>> {
    let mut lines = Vec::new();
    let mut line_start = source
        .get(..start)
        .and_then(|b| b.rfind('\n'))
        .map_or(0, |p| p + 1);
    let mut content_at = 0;
    for part in content.split('\n') {
        let line_end = source
            .get(line_start..)
            .and_then(|r| r.find('\n'))
            .map_or(source.len(), |p| p + line_start);
        let line = source.get(line_start..line_end)?;
        let part_start = if line.ends_with(part) {
            line_end - part.len()
        } else {
            // A table cell's content stops before the rest of its row.
            let from = line_start.max(start);
            if content_at != 0 || from > line_end {
                return None;
            }
            from + source.get(from..line_end)?.find(part)?
        };
        lines.push((content_at, part_start));
        content_at += part.len() + 1;
        line_start = line_end + 1;
    }
    Some(lines)
}

/// The content offset of source offset `at`, where a line of [`content_lines`] holds it.
pub(super) fn to_content(lines: &[(usize, usize)], content: &str, at: usize) -> Option<usize> {
    let k = lines.partition_point(|&(_, s)| s <= at).checked_sub(1)?;
    let &(c_at, s_at) = lines.get(k)?;
    let next = lines
        .get(k + 1)
        .map_or(content.len(), |&(n, _)| n.saturating_sub(1));
    let off = c_at + (at - s_at);
    (off < next.max(c_at + 1)).then_some(off)
}
