//! The HTML of a chain of nested includes holds every block (C2-A-171), and so does the input of a document transform.
use carve::api::{IncludeAnswer, ParseOptions, json, parse};
use carve::include::{Cause, Includes, Request};
use serde_json::{Value, json};
use std::sync::Arc;

const FILES: usize = 17;
const DEPTH: usize = 60;

/// A file of the chain: each line of `inner` in [`DEPTH`] quotes.
fn quoted(inner: &str) -> String {
    quoted_at(DEPTH, inner)
}

fn quoted_at(depth: usize, inner: &str) -> String {
    let quotes = "> ".repeat(depth);
    let mut text = String::new();
    for line in inner.lines() {
        text.push_str(format!("{quotes}{line}").trim_end());
        text.push('\n');
    }
    text
}

/// The answer to `call` for a chain of [`FILES`] files, the last of which is `last`.
fn chain(call: &str, top: &str, last: &str, extension: Option<&str>) -> String {
    let last = last.to_string();
    let resolver = move |request: &Request<'_>| {
        let at: usize = request.path.parse().map_err(|_| Cause::NotFound)?;
        let text = if at + 1 < FILES {
            quoted(&format!("lead{at}\n\n{{{{ {} }}}}", at + 1))
        } else {
            last.clone()
        };
        Ok(IncludeAnswer::new(text, request.path.to_string()))
    };
    let mut options = json!({});
    if let Some(name) = extension {
        options = json!({"extensions": [name], "renderers": {name: "standard"}});
    }
    let source = format!("{top}{}", quoted("{{ 1 }}"));
    let request = json!({"call": call, "source": source, "options": options});
    json::call_with_includes(&request.to_string(), Includes::new(Arc::new(resolver)))
}

fn html(top: &str, last: &str, extension: Option<&str>) -> String {
    let answer: Value =
        serde_json::from_str(&chain("render", top, last, extension)).expect("an answer");
    let html = answer.pointer("/ok/html").and_then(Value::as_str);
    html.unwrap_or_else(|| panic!("{answer}")).to_string()
}

#[test]
fn the_innermost_file_of_the_longest_chain_renders() {
    let html = html("", &quoted("INNERMOST"), None);
    for (text, count) in [
        ("<blockquote>", FILES * DEPTH),
        ("</blockquote>", FILES * DEPTH),
        ("<p>lead", FILES - 2),
        ("INNERMOST", 1),
    ] {
        assert_eq!(html.matches(text).count(), count, "{text}");
    }
}

#[test]
fn notes_and_references_of_the_innermost_file_resolve() {
    let top = "Top [^a]\n\n[^a]: first\n\n";
    let body = quoted("{#deep}\n= Deep\n\nSee </#deep>, [r][k] and [^n].");
    let html = html(top, &format!("{body}\n[^n]: second\n\n[k]: /u\n"), None);
    for text in [
        r#"id="deep""#,
        r##"<a href="#deep">Deep</a>"##,
        r#"<a href="/u">r</a>"#,
        r##"<a id="fnref2" href="#fn2" role="doc-noteref"><sup>2</sup></a>"##,
        r#"<li id="fn2">"#,
    ] {
        assert_eq!(html.matches(text).count(), 1, "{text}");
    }
}

#[test]
fn a_document_transform_keeps_the_whole_chain() {
    // The owned copy of the tree takes about 20 MB of stack at this depth in a debug build.
    let run = || {
        for name in ["cite", "glossary", "tabs", "index", "toc", "headingNumbers"] {
            check_transform(name);
        }
    };
    let thread = std::thread::Builder::new().stack_size(1 << 27).spawn(run);
    assert!(thread.expect("a thread").join().is_ok());
}

fn check_transform(name: &str) {
    let extension = format!("carve.{name}");
    let last = quoted("= Deep\n\nA :term[x] and :index[w]");
    let html = html("", &last, Some(&extension));
    let quotes = html.matches("<blockquote>").count();
    assert_eq!(quotes, FILES * DEPTH, "{name}");
    assert!(html.contains("Deep</h"), "{name}");
    let view = chain("renderView", "", &last, Some(&extension));
    let quotes = view.matches(r#""type":"block_quote""#).count();
    assert_eq!(quotes, FILES * DEPTH, "{name}");
}

/// A copy of a tree takes one stack frame per level, and a debug build the largest ones.
#[test]
fn the_tree_of_a_chain_is_copied_on_a_default_stack() {
    const LEVELS: usize = 99;
    let resolver = |request: &Request<'_>| {
        let at: usize = request.path.parse().map_err(|_| Cause::NotFound)?;
        let inner = if at + 1 < FILES {
            format!("{{{{ {} }}}}", at + 1)
        } else {
            "INNERMOST".to_string()
        };
        Ok(IncludeAnswer::new(
            quoted_at(LEVELS, &inner),
            request.path.to_string(),
        ))
    };
    let run = move || {
        let mut options = ParseOptions::default();
        options.includes = Some(Includes::new(Arc::new(resolver)));
        let tree = parse(&quoted_at(LEVELS, "{{ 1 }}"), &options).expect("a tree");
        let copy = std::thread::scope(|scope| {
            let small = std::thread::Builder::new().stack_size(2 << 20);
            let copy = small.spawn_scoped(scope, || tree.clone());
            copy.expect("a thread").join().expect("a copy")
        });
        assert_eq!(copy.document(), tree.document());
    };
    let thread = std::thread::Builder::new().stack_size(1 << 27).spawn(run);
    assert!(thread.expect("a thread").join().is_ok());
}
