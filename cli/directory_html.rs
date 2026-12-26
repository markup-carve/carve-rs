//! The ids and URLs of raw HTML that the directory import checks, read as carve-js reads them.

use std::collections::HashSet;

use html5ever::tendril::TendrilSink;
use html5ever::{QualName, local_name, ns};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// The elements of an HTML fragment. The `template` context is the one parse5 takes by default:
/// it keeps a table part that stands outside a table.
fn html_elements(html: &str) -> Vec<Handle> {
    let context = QualName::new(None, ns!(html), local_name!("template"));
    let options = html5ever::ParseOpts::default();
    let dom =
        html5ever::parse_fragment(RcDom::default(), options, context, Vec::new(), true).one(html);
    let mut elements = Vec::new();
    let mut pending = vec![dom.document.clone()];
    while let Some(node) = pending.pop() {
        for child in node.children.borrow().iter() {
            if matches!(child.data, NodeData::Element { .. }) {
                elements.push(child.clone());
                pending.push(child.clone());
            }
        }
    }
    elements
}

pub(super) fn html_ids(html: &str) -> HashSet<String> {
    let mut ids = HashSet::new();
    for element in html_elements(html) {
        if let NodeData::Element { name, attrs, .. } = &element.data {
            for attr in attrs.borrow().iter() {
                if &*attr.name.local == "id" || (&*attr.name.local == "name" && &*name.local == "a")
                {
                    ids.insert(attr.value.to_string());
                }
            }
        }
    }
    ids
}

fn normalize_html_url(value: &str) -> String {
    value
        .trim_matches(|ch| ch <= '\u{20}')
        .chars()
        .filter(|ch| !matches!(ch, '\t' | '\n' | '\r'))
        .collect()
}

fn srcset_urls(value: &str) -> Vec<String> {
    let bytes = value.as_bytes();
    let mut urls = Vec::new();
    let mut index = 0;
    let space = |byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c');
    while index < bytes.len() {
        while index < bytes.len() && (space(bytes[index]) || bytes[index] == b',') {
            index += 1;
        }
        let start = index;
        while index < bytes.len() && !space(bytes[index]) {
            index += 1;
        }
        let raw = &value[start..index];
        let url = raw.trim_end_matches(',');
        if !url.is_empty() {
            urls.push(normalize_html_url(url));
        }
        if raw.ends_with(',') {
            continue;
        }
        let mut in_parentheses = false;
        while index < bytes.len() {
            let byte = bytes[index];
            index += 1;
            if byte == b'(' {
                in_parentheses = true;
            } else if byte == b')' {
                in_parentheses = false;
            } else if byte == b',' && !in_parentheses {
                break;
            }
        }
    }
    urls
}

/// The URLs of an HTML fragment, each with whether only a person can check it.
pub(super) fn html_urls(html: &str) -> Vec<(String, bool)> {
    let mut urls = Vec::new();
    for element in html_elements(html) {
        if let NodeData::Element { name, attrs, .. } = &element.data {
            for attr in attrs.borrow().iter() {
                record_html_url(&mut urls, &attr.name.local, &name.local, &attr.value);
            }
        }
    }
    urls
}

/// Whether a srcset holds a `data:` URL, whose commas split no candidates.
fn has_data_url(srcset: &str) -> bool {
    let lower = srcset.to_ascii_lowercase();
    lower.match_indices("data:").any(|(at, _)| {
        !lower[..at].ends_with(|before: char| before.is_ascii_alphanumeric() || before == '_')
    })
}

fn record_html_url(urls: &mut Vec<(String, bool)>, key: &str, tag: &str, value: &str) {
    if key == "srcset" || key == "imagesrcset" {
        let value = value.to_string();
        if has_data_url(&value) {
            urls.push((value, true));
        } else {
            for target in srcset_urls(&value) {
                urls.push((target, false));
            }
        }
    } else if key == "href"
        || key == "src"
        || key == "poster"
        || (key == "data" && tag == "object")
        || (key == "action" && tag == "form")
        || (key == "formaction" && (tag == "button" || tag == "input"))
    {
        urls.push((normalize_html_url(value), false));
    }
}
