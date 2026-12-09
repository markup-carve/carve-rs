//! Carry GFM container directive names and attributes through comrak's HTML.

use comrak::nodes::{AstNode, NodeHtmlBlock, NodeValue};

pub(super) fn has_named_opener(input: &str) -> bool {
    if !input.contains(":::") {
        return false;
    }
    let candidates: Vec<_> = input
        .lines()
        .enumerate()
        .filter_map(|(line_number, line)| named_opener(line).then_some(line_number))
        .collect();
    if candidates.is_empty() {
        return false;
    }
    if !input.lines().any(might_hold_code_block) {
        return true;
    }
    let code = code_block_lines(input);
    candidates
        .into_iter()
        .any(|line| code.get(line).is_some_and(|inside_code| !inside_code))
}

fn might_hold_code_block(line: &str) -> bool {
    let rest = line.trim_start_matches([' ', '\t']);
    let content = content_line(line);
    line.starts_with('\t')
        || line.len() - rest.len() >= 4
        || content.starts_with("```")
        || content.starts_with("~~~")
}

fn named_opener(line: &str) -> bool {
    let line = content_line(line);
    let Some(tail) = line.strip_prefix(":::") else {
        return false;
    };
    let info = tail.trim_start_matches(':').trim_end_matches([' ', '\t']);
    let name = info
        .split_once(['{', '['])
        .map_or(info, |(name, _)| name)
        .trim_end_matches([' ', '\t']);
    valid_name(name) && opening_tag(info).is_some()
}

fn content_line(mut line: &str) -> &str {
    loop {
        line = line.trim_start_matches([' ', '\t']);
        if let Some(after) = line.strip_prefix('>') {
            line = after.strip_prefix(' ').unwrap_or(after);
        } else if let Some(after) = crate::api::gfm::list_marker(line) {
            line = after;
        } else {
            return line;
        }
    }
}

fn code_block_lines(input: &str) -> Vec<bool> {
    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, input, &comrak::Options::default());
    let mut code = vec![false; input.lines().count()];
    for node in root.descendants() {
        let data = node.data.borrow();
        if matches!(&data.value, NodeValue::CodeBlock(_)) {
            for line in data.sourcepos.start.line..=data.sourcepos.end.line {
                if let Some(slot) = code.get_mut(line.saturating_sub(1)) {
                    *slot = true;
                }
            }
        }
    }
    code
}

fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// A blank line between two blocks of a directive in a list item makes the list loose, as micromark reads it; comrak
/// keeps the list tight, and its blocks lose their `<p>` once [`restore`] lifts them into the item.
pub(super) fn loosen_spread_lists<'a>(root: &'a AstNode<'a>, options: &comrak::Options<'_>) {
    if !options.extension.block_directive {
        return;
    }
    for node in root.descendants() {
        if !matches!(node.data.borrow().value, NodeValue::BlockDirective(_)) {
            continue;
        }
        let spread = node.children().zip(node.children().skip(1)).any(|(a, b)| {
            b.data.borrow().sourcepos.start.line > a.data.borrow().sourcepos.end.line + 1
        });
        let list = node
            .parent()
            .filter(|item| matches!(item.data.borrow().value, NodeValue::Item(_)))
            .and_then(comrak::arena_tree::Node::parent);
        if spread
            && let Some(list) = list
            && let NodeValue::List(list) = &mut list.data.borrow_mut().value
        {
            list.tight = false;
        }
    }
}

pub(super) fn restore<'a>(arena: &'a comrak::Arena<'a>, root: &'a AstNode<'a>, read: &str) {
    if !read.contains(":::") {
        return;
    }
    let directives: Vec<_> = root
        .descendants()
        .filter(|node| matches!(node.data.borrow().value, NodeValue::BlockDirective(_)))
        .collect();
    let lines: Vec<_> = read.lines().collect();
    for node in directives {
        let open = {
            let data = node.data.borrow();
            let NodeValue::BlockDirective(directive) = &data.value else {
                continue;
            };
            opening_tag(&directive.info)
        };
        let Some((open, close)) = open else {
            if node.children().next().is_none()
                && matches!(&node.data.borrow().value, NodeValue::BlockDirective(d) if d.info.is_empty())
            {
                let pos = node.data.borrow().sourcepos.start;
                let width = lines
                    .get(pos.line.saturating_sub(1))
                    .and_then(|line| line.get(pos.column.saturating_sub(1)..))
                    .map_or(3, |line| {
                        line.bytes().take_while(|&b| b == b':').count().max(3)
                    });
                node.data.borrow_mut().value = NodeValue::Paragraph;
                node.append(arena.alloc(NodeValue::Text(":".repeat(width).into()).into()));
            }
            continue;
        };
        let block = |html| arena.alloc(NodeValue::HtmlBlock(NodeHtmlBlock::new(html)).into());
        node.insert_before(block(format!("{open}\n")));
        for child in node.children().collect::<Vec<_>>() {
            node.insert_before(child);
        }
        node.insert_before(block(format!("{close}\n")));
        node.detach();
    }
}

fn opening_tag(info: &str) -> Option<(String, &'static str)> {
    let (name, attrs) = match info.split_once('{') {
        Some((name, attrs)) => (name.trim(), attrs.strip_suffix('}')?),
        None => (info.trim(), ""),
    };
    let (name, title) = match name.split_once('[') {
        Some((name, title)) => (name, Some(title.strip_suffix(']')?)),
        None => (name, None),
    };
    if !valid_name(name) {
        return None;
    }
    let admonition = matches!(
        name,
        "note" | "tip" | "warning" | "danger" | "info" | "success" | "example" | "quote"
    );
    let (tag, class) = if admonition {
        ("aside", format!("admonition {name}"))
    } else {
        ("div", name.to_string())
    };
    let attributes = read_attributes(attrs, class)?;
    let mut html = format!("<{tag} class=\"{}\"", super::escape(&attributes.classes));
    if let Some(id) = attributes.id {
        html.push_str(" id=\"");
        html.push_str(&super::escape(id));
        html.push('"');
    }
    for (key, value) in attributes.pairs {
        html.push(' ');
        html.push_str(&super::escape(key));
        html.push_str("=\"");
        html.push_str(&super::escape(value));
        html.push('"');
    }
    html.push('>');
    if let Some(title) = title {
        html.push_str(if admonition {
            "<p class=\"admonition-title\">"
        } else {
            "<p class=\"div-label\">"
        });
        html.push_str(&super::escape(title));
        html.push_str("</p>");
    }
    Some((html, if admonition { "</aside>" } else { "</div>" }))
}

struct Attributes<'a> {
    classes: String,
    id: Option<&'a str>,
    pairs: Vec<(&'a str, &'a str)>,
}

fn read_attributes(attrs: &str, classes: String) -> Option<Attributes<'_>> {
    let mut mapped = Attributes {
        classes,
        id: None,
        pairs: Vec::new(),
    };
    for attr in attribute_tokens(attrs)? {
        if let Some(value) = attr.strip_prefix('.') {
            mapped.classes.push(' ');
            mapped.classes.push_str(value);
            continue;
        }
        if let Some(value) = attr.strip_prefix('#') {
            mapped.id = Some(value);
            continue;
        }
        let (key, value) = attr.split_once('=').unwrap_or((attr, ""));
        if key.is_empty() || key.starts_with(':') {
            return None;
        }
        let value = value.trim_matches(['\'', '"']);
        if key.eq_ignore_ascii_case("class") {
            if !value.is_empty() {
                mapped.classes.push(' ');
                mapped.classes.push_str(value);
            }
            continue;
        }
        if key.eq_ignore_ascii_case("id") {
            mapped.id = Some(value);
            continue;
        }
        mapped.pairs.push((key, value));
    }
    Some(mapped)
}

fn attribute_tokens(attrs: &str) -> Option<Vec<&str>> {
    let mut tokens = Vec::new();
    let mut start = None;
    let mut quote = None;
    for (at, ch) in attrs.char_indices() {
        if quote == Some(ch) {
            quote = None;
        } else if quote.is_none() {
            if ch == '\'' || ch == '"' {
                quote = Some(ch);
            } else if ch.is_ascii_whitespace()
                && let Some(from) = start.take()
            {
                tokens.push(&attrs[from..at]);
            }
        }
        if !ch.is_ascii_whitespace() && start.is_none() {
            start = Some(at);
        }
    }
    if quote.is_some() {
        return None;
    }
    if let Some(from) = start {
        tokens.push(&attrs[from..]);
    }
    Some(tokens)
}
