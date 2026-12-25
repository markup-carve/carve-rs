//! C2-N-090: a snippet definition renders nothing, so its index terms count where a use copies them (carve#8814).
use carve::api::extensions::{self, IndexOptions};
use carve::api::{Carve, RenderOptions};
use std::fmt::Write;

const INDEX: &str = "::: index\n:::\n";

fn html(source: &str) -> String {
    let mut host = Carve::new();
    host.register(extensions::index(IndexOptions::default()))
        .unwrap();
    host.render(source, &RenderOptions::default()).unwrap()
}

fn links(source: &str) -> Vec<String> {
    let html = html(source);
    let targets = html.split("href=\"#").skip(1);
    targets
        .map(|rest| rest[..rest.find('"').unwrap()].to_string())
        .collect()
}

#[test]
fn a_term_has_one_link_to_the_use_of_its_snippet() {
    let expected = "<p>x <span id=\"idx-k1-1\" class=\"index-term\"></span></p>\n<div class=\"index\">\n  \
        <ul class=\"index\">\n    <li>k1 <a href=\"#idx-k1-1\" class=\"index-backref\" aria-label=\"Back to k1\">↩</a></li>\n  \
        </ul>\n</div>";
    let source = format!("{{$s}}: x :index[k1]\n\n{{{{ $s }}}}\n\n{INDEX}");
    assert_eq!(html(&source), expected);
}

#[test]
fn a_term_of_an_unused_snippet_has_no_entry() {
    let unused = format!("{{$s}}: x :index[k1]\n\n{INDEX}");
    assert_eq!(html(&unused), html(INDEX));
    let other = format!("{{$s}}: :index[k1]\n\n:index[k2]\n\n{INDEX}");
    assert_eq!(links(&other), ["idx-k2-1"]);
}

#[test]
fn a_term_counts_once_for_each_use() {
    let source = format!(
        "{{$s}}: :index[k]\n\n{{$t}}: a {{{{ $s }}}} b {{{{ $s }}}}\n\n{{{{ $t }}}}\n\n:index[k]\n\n{INDEX}"
    );
    assert_eq!(links(&source), ["idx-k-1", "idx-k-2", "idx-k-3"]);
}

#[test]
fn many_unused_snippets_keep_the_output_within_the_budget() {
    let mut source = String::new();
    for at in 0..2000 {
        write!(source, "{{$s{at}}}: :index[u{at}]\n\n").unwrap();
    }
    write!(source, ":index[{}]\n\n", "a".repeat(30_000)).unwrap();
    source.push_str(&format!("{INDEX}\n").repeat(200));
    assert!(html(&source).len() < 1_400_000);
}
