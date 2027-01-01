//! Nested extension blocks in a chain of includes copy no body per level. Counts allocated bytes
//! instead of time.

use super::writer_losses_6350::BYTES;
use carve::api::{IncludeAnswer, json};
use carve::include::{Cause, Includes, Request};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// The HTML of `source` with the included `files`.
fn render(extensions: &[&str], source: &str, files: HashMap<String, String>) -> String {
    let resolver = move |request: &Request<'_>| {
        let text = files.get(request.path).ok_or(Cause::NotFound)?;
        Ok(IncludeAnswer::new(text.clone(), request.path.to_string()))
    };
    let mut extensions = extensions.to_vec();
    extensions.dedup();
    let renderers: HashMap<_, _> = extensions.iter().map(|name| (*name, "standard")).collect();
    let options = json!({"extensions": extensions, "renderers": renderers});
    let request = json!({"call": "render", "source": source, "options": options}).to_string();
    let includes = Includes::new(Arc::new(resolver));
    let reply = json::call_with_includes(&request, includes);
    let reply: Value = serde_json::from_str(&reply).expect("reply");
    let html = reply.pointer("/ok/html").and_then(Value::as_str);
    html.unwrap_or_else(|| panic!("{reply}")).to_string()
}

/// A chain of `files` files, each with `blocks` nested blocks of `name` around the next file.
fn chain(extension: &str, name: &str, blocks: usize, files: usize) -> String {
    let text = |i: usize| {
        let inner = if i + 1 < files {
            format!("{{{{ {} }}}}", i + 1)
        } else {
            "end".to_string()
        };
        (0..blocks).fold(format!("{inner}\n"), |body, level| {
            let fence = ":".repeat(level + 3);
            format!("{fence} {name}\n{body}{fence}\n")
        })
    };
    let included = (1..files).map(|i| (i.to_string(), text(i))).collect();
    render(&[extension], &text(0), included)
}

const KINDS: [(&str, &str, &str); 3] = [
    ("carve.tocPlacement", "toc", "<nav"),
    ("carve.details", "details", "<details"),
    ("carve.spoilerBlock", "spoiler", "<details"),
];

/// The work of a render follows the size of its tree: a copy per level makes it cubic in the chain.
#[test]
fn a_chain_of_nested_extensions_allocates_by_the_size_of_its_tree() {
    for (extension, name, tag) in KINDS {
        let bytes = |files: usize| {
            let before = BYTES.get();
            let html = chain(extension, name, 20, files);
            let bytes = BYTES.get() - before;
            assert_eq!(html.matches(tag).count(), 20 * files, "{name}");
            assert_eq!(html.matches("end").count(), 1, "{name}");
            bytes
        };
        let (short, long) = (bytes(4), bytes(8));
        // Each claim holds its body twice, so the tree of twice the chain is up to four times as large.
        assert!(long * 10 < short * 45, "{name}: {short} and {long} bytes");
    }
}
