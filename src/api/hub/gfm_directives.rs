//! Carry GFM container directive names and attributes through comrak's HTML.

use comrak::nodes::{AstNode, NodeHtmlBlock, NodeValue};

pub(super) fn has_named_opener(input: &str) -> bool {
    if !input.contains(":::") {
        return false;
    }
    input.lines().any(|line| {
        let line = line.trim_start_matches([' ', '\t']);
        let Some(tail) = line.strip_prefix(":::") else {
            return false;
        };
        let name = tail.trim_start_matches(':').trim_start();
        name.as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
    })
}

pub(super) fn restore<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a AstNode<'a>,
    read: &str,
    gfm: bool,
) {
    if !gfm || !read.contains(":::") {
        return;
    }
    let directives: Vec<_> = root
        .descendants()
        .filter(|node| matches!(node.data.borrow().value, NodeValue::BlockDirective(_)))
        .collect();
    for node in directives {
        let open = {
            let data = node.data.borrow();
            let NodeValue::BlockDirective(directive) = &data.value else {
                continue;
            };
            opening_tag(&directive.info)
        };
        let Some((open, close)) = open else {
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
    if name.is_empty() || name.contains(char::is_whitespace) {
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
    let (classes, id, pairs) = read_attributes(attrs, class)?;
    let mut html = format!("<{tag} class=\"{}\"", super::escape(&classes));
    if let Some(id) = id {
        html.push_str(&format!(" id=\"{}\"", super::escape(id)));
    }
    for (key, value) in pairs {
        html.push_str(&format!(
            " {}=\"{}\"",
            super::escape(key),
            super::escape(value)
        ));
    }
    html.push('>');
    Some((html, if admonition { "</aside>" } else { "</div>" }))
}

fn read_attributes<'a>(
    attrs: &'a str,
    mut classes: String,
) -> Option<(String, Option<&'a str>, Vec<(&'a str, &'a str)>)> {
    let mut id = None;
    let mut pairs = Vec::new();
    for attr in attribute_tokens(attrs)? {
        if let Some(value) = attr.strip_prefix('.') {
            classes.push(' ');
            classes.push_str(value);
            continue;
        }
        if let Some(value) = attr.strip_prefix('#') {
            id = Some(value);
            continue;
        }
        let (key, value) = attr.split_once('=').unwrap_or((attr, ""));
        if key.is_empty() {
            return None;
        }
        let value = value.trim_matches(['\'', '"']);
        if key.eq_ignore_ascii_case("class") {
            if !value.is_empty() {
                classes.push(' ');
                classes.push_str(value);
            }
            continue;
        }
        if key.eq_ignore_ascii_case("id") {
            id = Some(value);
            continue;
        }
        pairs.push((key, value));
    }
    Some((classes, id, pairs))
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
            } else if ch.is_ascii_whitespace() {
                if let Some(from) = start.take() {
                    tokens.push(&attrs[from..at]);
                }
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
