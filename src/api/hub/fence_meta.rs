//! carve#7851: the info string after a fence's language does not reach the tree, so each one is reported.

use super::super::Entry;
use super::super::record::ByteRange;

/// Records the input line of each fence whose info string holds more than the language.
pub(super) fn record(root: comrak::nodes::Node<'_>, sink: &mut super::Sink) {
    for node in root.descendants() {
        let data = node.data.borrow();
        if let comrak::nodes::NodeValue::CodeBlock(block) = &data.value
            && block.fenced
            && block.info.trim().contains([' ', '\t'])
            && crate::fence_line_options::LineOptions::from_info(&block.info).is_none()
        {
            sink.fence_meta_lines
                .push(sink.fence_line_base + data.sourcepos.start.line);
        }
    }
}

/// One `import-attribute-dropped` per fence opener on `lines` (1-based lines of `input`), ranged over its meta
/// where the line spells one.
pub(crate) fn losses(input: &str, lines: &[usize]) -> Vec<Entry> {
    let starts = line_starts(input);
    let mut lines = lines.to_vec();
    lines.sort_unstable();
    lines.dedup();
    lines
        .into_iter()
        .filter_map(|line| {
            let start = *starts.get(line.checked_sub(1)?)?;
            let end = starts.get(line).copied().unwrap_or(input.len());
            let text = input.get(start..end)?.trim_end_matches(['\n', '\r']);
            // comrak splits the info string after decoding it; a meta behind an entity such as `&#32;` has no
            // span of its own.
            Some(entry(
                meta_span(text).map(|(from, to)| (start + from, start + to)),
            ))
        })
        .collect()
}

/// Line starts after LF, CRLF and a lone CR, as the hub reads lines.
pub(super) fn line_starts(input: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let mut bytes = input.bytes().enumerate().peekable();
    while let Some((at, byte)) = bytes.next() {
        if byte == b'\r' && bytes.peek().is_some_and(|&(_, next)| next == b'\n') {
            continue;
        }
        if byte == b'\r' || byte == b'\n' {
            starts.push(at + 1);
        }
    }
    starts
}

/// The byte span of the text after the language of the fence that `line` opens; container markers hold no
/// backtick or tilde, so the first one starts the fence.
fn meta_span(line: &str) -> Option<(usize, usize)> {
    let fence = line.find(['`', '~'])?;
    let mark = *line.as_bytes().get(fence)?;
    let info = fence + line[fence..].bytes().take_while(|&b| b == mark).count();
    let language = info + blank_run(&line[info..]);
    let after = language + line[language..].find([' ', '\t'])?;
    let from = after + blank_run(&line[after..]);
    let to = line.trim_end_matches([' ', '\t']).len();
    (to > from).then_some((from, to))
}

fn blank_run(text: &str) -> usize {
    text.bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count()
}

fn entry(span: Option<(usize, usize)>) -> Entry {
    Entry {
        code: "import-attribute-dropped".into(),
        severity: "warning".into(),
        channel: "render-loss".into(),
        message: "Code fence info after the language dropped".into(),
        path: None,
        range: span.map(|(start_offset, end_offset)| ByteRange {
            start_offset,
            end_offset,
        }),
        file: None,
        foreign_type: Some("codeFencedFenceMeta".into()),
        included_by: Vec::new(),
        mark: crate::api::WriterMark::None,
        assessment: None,
    }
}
