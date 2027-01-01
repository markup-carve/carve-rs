//! Math rewrites, line endings and frontmatter of a Markdown import.

use super::{dollar_math, enclosing, escape};

/// Each dollar math span as the 0.1 rules read it (carve#7155).
pub(super) fn rewrite_math<'a>(
    arena: &'a comrak::Arena<'a>,
    root: comrak::nodes::Node<'a>,
    text: &str,
    options: &comrak::Options<'_>,
) {
    use comrak::nodes::NodeValue;
    let mut plain = options.clone();
    plain.extension.math_dollars = false;
    plain.extension.math_code = false;
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let spans: Vec<_> = enclosing(root, |n| n.data.borrow().value.block())
        .filter(|(node, _)| matches!(node.data.borrow().value, NodeValue::Math(_)))
        .collect();
    for (node, block) in spans {
        match block.and_then(|block| dollar_math::formula(node, block, text, &starts)) {
            // Read again as inline Markdown without math.
            Some(dollar_math::Formula::Text(source)) => {
                let doc = comrak::parse_document(arena, &source, &plain);
                let inline = doc
                    .first_child()
                    .filter(|p| matches!(p.data.borrow().value, NodeValue::Paragraph));
                for child in inline.iter().flat_map(|p| p.children().collect::<Vec<_>>()) {
                    child.detach();
                    node.insert_before(child);
                }
            }
            // An image description is plain text, so math there keeps only its content.
            Some(dollar_math::Formula::Math { value, .. }) if in_image(node) => {
                node.insert_before(arena.alloc(NodeValue::Text(value.into()).into()));
            }
            Some(dollar_math::Formula::Math { display, value }) => {
                let html = NodeValue::HtmlInline(math_html(display, &value));
                node.insert_before(arena.alloc(html.into()));
            }
            None => continue,
        }
        node.detach();
    }
}

fn in_image(node: comrak::nodes::Node<'_>) -> bool {
    node.ancestors()
        .any(|n| matches!(n.data.borrow().value, comrak::nodes::NodeValue::Image(_)))
}

/// Math as the Carve render spells it, which the HTML importer reads back as a typed formula.
pub(super) fn math_html(display: bool, value: &str) -> String {
    if display {
        format!(r#"<span class="math display">\[{}\]</span>"#, escape(value))
    } else {
        format!(r#"<span class="math inline">\({}\)</span>"#, escape(value))
    }
}

/// `CommonMark` reads CR and CRLF as line endings, so no node keeps a CR (carve-rs#4640).
/// A reread may change byte widths elsewhere; the guarded `\(` pairs retain
/// their order, so carry their positions to the source used for references.
pub(super) fn mapped_shields(before: &str, after: &str, shields: &[usize]) -> Vec<usize> {
    if shields.is_empty() || before == after {
        return shields.to_vec();
    }
    let old: Vec<_> = before.match_indices("\\(").map(|(at, _)| at).collect();
    let new: Vec<_> = after.match_indices("\\(").map(|(at, _)| at).collect();
    if old.len() != new.len() {
        return Vec::new();
    }
    shields
        .iter()
        .filter_map(|at| {
            old.binary_search(at)
                .ok()
                .and_then(|index| new.get(index).copied())
        })
        .collect()
}

pub(super) fn lf_endings(input: &str) -> std::borrow::Cow<'_, str> {
    if input.contains('\r') {
        std::borrow::Cow::Owned(input.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        std::borrow::Cow::Borrowed(input)
    }
}

/// A closed frontmatter at the start, after at most one U+FEFF: the format,
/// the text between the fences and the input after the closer. The hub reads
/// it instead of comrak, which misses a closer on the opener's next line,
/// blanks after the opener and CR line endings (carve-rs#4633). A bare fence
/// claims the block only when its body has a mapping shape (carve#2799); a
/// typed `---` opener with a supported Markdown name claims it whatever the
/// body (carve#7197). Carve source parsing has a wider set of names.
pub(super) fn split_frontmatter(input: &str) -> Option<(String, String, &str)> {
    fn line(text: &str) -> (&str, &str) {
        let end = text.find(['\r', '\n']).unwrap_or(text.len());
        let (line, rest) = text.split_at(end);
        let rest = rest
            .strip_prefix("\r\n")
            .or_else(|| rest.strip_prefix(['\r', '\n']))
            .unwrap_or(rest);
        (line, rest)
    }
    let is_fence = |l: &str, d: &str| {
        l.strip_prefix(d)
            .is_some_and(|r| r.trim_matches([' ', '\t']).is_empty())
    };
    let start = input.strip_prefix('\u{feff}').unwrap_or(input);
    let (opener, mut rest) = line(start);
    let (delimiter, format, typed) = if is_fence(opener, "+++") {
        ("+++", "toml".to_string(), false)
    } else {
        let typed = crate::block::shapes::typed_frontmatter_opener(opener);
        let format = crate::block::shapes::frontmatter_opener(opener)?;
        if typed && !matches!(format.as_str(), "yaml" | "toml" | "json") {
            return None;
        }
        ("---", format, typed)
    };
    if opener.len() == start.len() {
        return None;
    }
    let mut value = String::new();
    let mut mapping = (typed || delimiter == "+++").then_some(true);
    while !rest.is_empty() {
        let (l, after) = line(rest);
        if is_fence(l, delimiter) {
            return mapping.unwrap_or(false).then_some((format, value, after));
        }
        if mapping.is_none() {
            mapping = mapping_shape_line(l, &format);
        }
        value.push_str(l);
        value.push('\n');
        rest = after;
    }
    None
}

/// Whether an import of the Markdown `text` takes its start as frontmatter.
pub(crate) fn opens_frontmatter(text: &str) -> bool {
    split_frontmatter(text).is_some()
}

/// The shape test of carve#2799: ignore leading blank and comment lines, then
/// inspect the first content line at column zero. This is deliberately not a
/// full YAML or TOML parse; malformed values still count as metadata.
pub(super) fn mapping_shape_line(line: &str, format: &str) -> Option<bool> {
    match line.as_bytes().first().copied() {
        None | Some(b'#') => return None,
        Some(b' ' | b'\t') => {
            let trimmed = line.trim_start_matches([' ', '\t']);
            return (!trimmed.is_empty() && !trimmed.starts_with('#')).then_some(false);
        }
        _ => {}
    }
    Some(match format {
        "yaml" => yaml_mapping_shape(line),
        "toml" => toml_mapping_shape(line),
        _ => false,
    })
}

pub(super) fn yaml_mapping_shape(first: &str) -> bool {
    let key_end = match first.as_bytes().first().copied() {
        Some(quote @ (b'\'' | b'"')) => match quoted_key_end(first.as_bytes(), quote) {
            Some(end) => end,
            None => return false,
        },
        Some(b'-' | b'[' | b'{' | b'#') | None => return false,
        _ => first.find(':').unwrap_or(first.len()),
    };
    first.as_bytes().get(key_end) == Some(&b':')
        && matches!(first.as_bytes().get(key_end + 1), None | Some(b' ' | b'\t'))
}

pub(super) fn quoted_key_end(bytes: &[u8], quote: u8) -> Option<usize> {
    let mut at = 1;
    while let Some(&current) = bytes.get(at) {
        let next = bytes.get(at + 1);
        let escaped = (quote == b'"' && current == b'\\' && next.is_some())
            || (quote == b'\'' && current == b'\'' && next == Some(&quote));
        if escaped {
            at += 2;
        } else if current == quote {
            break;
        } else {
            at += 1;
        }
    }
    (bytes.get(at) == Some(&quote)).then_some(at + 1)
}

pub(super) fn toml_mapping_shape(first: &str) -> bool {
    if first.starts_with('[') {
        return true;
    }
    first.find('=').is_some_and(|at| {
        let key = first[..at].trim_end_matches([' ', '\t']);
        !key.is_empty() && !key.starts_with([' ', '\t'])
    })
}

/// Every list opening tag of the library HTML is a list of the tree in
/// document order: raw HTML went into placeholders and text is escaped. Each
/// tight one gets `data-carve-tight` (C2-M-033).
pub(super) fn mark_tight(html: &str, tight: &[bool]) -> String {
    let mut out = String::with_capacity(html.len() + tight.len() * 20);
    let mut flags = tight.iter();
    let mut done = 0;
    // One pass: a find per tag kind rescans to the end when that kind never occurs (carve-rs#5288).
    for (at, _) in html.match_indices('<') {
        let name = html.as_bytes().get(at + 1..at + 3);
        if !matches!(name, Some(b"ul" | b"ol")) {
            continue;
        }
        out.push_str(&html[done..at + 3]);
        if flags.next().copied().unwrap_or(false) {
            out.push_str(r#" data-carve-tight="""#);
        }
        done = at + 3;
    }
    out.push_str(&html[done..]);
    out
}
