//! Snippet copies and copied titles in the innermost file of a long chain of includes keep their file (C2-N-092).

use crate::titles_8925::{host, images, numbers, toc};
use carve::api::{Carve, IncludeAnswer, ParseOptions, RenderOptions, Tree, parse};
use carve::include::{Cause, Includes, Request};
use std::sync::Arc;

const FILES: usize = 17;
const DEPTH: usize = 50;
const LAST: &str = "{$s}: ![A][r]\n\n{#deep}\n= Deep {{ $s }}\n\n{{ $s }}\n\n[r]: /q\n";

fn quoted(inner: &str) -> String {
    format!("{}{inner}\n", "> ".repeat(DEPTH))
}

fn chain(word: &str) -> Tree {
    let resolver = |request: &Request<'_>| {
        let at: usize = request.path.parse().map_err(|_| Cause::NotFound)?;
        let text = if at + 1 < FILES {
            quoted(&format!("{{{{ {} }}}}", at + 1))
        } else {
            LAST.to_string()
        };
        Ok(IncludeAnswer::new(text, request.path.to_string()))
    };
    let mut options = ParseOptions::default();
    options.includes = Some(Includes::new(Arc::new(resolver)));
    let source = format!("{word} </#deep>\n\n[r]: /outer\n\n{}", quoted("{{ 1 }}"));
    parse(&source, &options).unwrap()
}

/// The owned copy of a tree this deep takes a large stack in a debug build.
fn on_large_stack(test: fn()) {
    let thread = std::thread::Builder::new().stack_size(1 << 27).spawn(test);
    thread.unwrap().join().unwrap();
}

/// Each host with the number of images it writes. A plain cross-reference copies only the text of a title.
fn hosts() -> [(Carve, usize); 3] {
    [
        (host(vec![]), 2),
        (host(vec![numbers()]), 3),
        (host(vec![toc(), numbers()]), 3),
    ]
}

#[test]
fn a_copy_in_the_innermost_file_is_read_there() {
    on_large_stack(|| {
        for (host, count) in hosts() {
            let html = host
                .render_tree(&chain("See"), &RenderOptions::default())
                .unwrap();
            assert_eq!(images(&html), vec!["/q"; count]);
        }
    });
}

#[test]
fn a_diff_reads_a_copy_of_the_innermost_file_there() {
    on_large_stack(|| {
        for (host, count) in hosts() {
            let options = RenderOptions::default();
            let diff = host
                .render_diff(&chain("Old"), &chain("New"), &options)
                .unwrap();
            let images = images(&diff);
            assert!(
                images.len() >= count && images.iter().all(|src| src == "/q"),
                "{images:?}"
            );
        }
    });
}
