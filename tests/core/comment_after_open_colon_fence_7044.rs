//! carve#7044, C2-W-123: a line comment after a list whose item ends with a colon container
//! holding a fence leaves that fence and the container open, so the comment closes the item.
//! Port of carve-php 0.1.18
//! `tests/TestCase/Parser/BelowColumnCommentInChildContainerTest.php::testBelowColumnCommentLineDoesNotCloseItsItem`.

use carve::api::{self, Carve, EncodeOptions, ParseOptions};
use serde_json::Value;
use std::fmt::Write as _;

fn tree(source: &str) -> Value {
    let encoded = api::encode_tree_with(
        &Carve::new()
            .parse(source, &ParseOptions::default())
            .unwrap(),
        {
            let mut value = EncodeOptions::default();
            value.positions = false;
            value
        },
    );
    let mut tree: Value = serde_json::from_str(&encoded).unwrap();
    tree.as_object_mut().unwrap().remove("srcByteLength");
    tree
}

fn fmt(source: &str) -> String {
    Carve::new()
        .format(source, &carve::api::FormatOptions::default())
        .unwrap()
}

#[test]
fn the_comment_after_the_open_fence_keeps_its_place() {
    let source = "- ::: box\n  %%%%\n%% j\n  x\n";
    let written = fmt(source);
    assert_eq!(written, "- ::: box\n  %%%\n%% j\n\nx\n");
    assert_eq!(tree(&written), tree(source));
}

#[test]
fn every_colon_container_and_host_round_trips() {
    let hosts = [("- ", "  "), ("1. ", "   "), ("[^n]: ", "  ")];
    let colons = ["::: box", "::: note", "::: |", "::: >"];
    let fences = [("%%%%", ""), ("```", "")];
    let mut variants = 0;
    for (host, pad) in hosts {
        for outer in colons {
            for inner in ["", "::: warning"] {
                for (fence, _) in fences {
                    let mut source = String::new();
                    if host.starts_with("[^") {
                        source.push_str("r[^n]\n\n");
                    }
                    writeln!(source, "{host}{outer}").unwrap();
                    if !inner.is_empty() {
                        writeln!(source, "{pad}{inner}").unwrap();
                    }
                    writeln!(source, "{pad}{fence}\n{pad}body\n%% j\n  x").unwrap();
                    let written = fmt(&source);
                    assert_eq!(
                        tree(&written),
                        tree(&source),
                        "{source:?} wrote {written:?}"
                    );
                    assert_eq!(fmt(&written), written, "{source:?}");
                    variants += 1;
                }
            }
        }
    }
    assert_eq!(variants, 48);
}
