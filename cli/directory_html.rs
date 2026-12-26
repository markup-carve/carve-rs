//! The URLs of raw HTML that the directory import checks, read as carve-js reads them.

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
    for element in crate::import::raw_elements::raw_elements(html) {
        for (name, value) in &element.attrs {
            record_html_url(&mut urls, name, &element.name, value);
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
