//! carve#8748: the index budget counts an entry as this render writes it, with the definitions of the file that the
//! index stands in.
use carve::api::extensions::{self, IndexOptions};
use carve::api::{Carve, IncludeAnswer, RenderOptions, UrlPolicy};
use carve::include::{Cause, Includes, Request};
use std::sync::Arc;

const INDEXES: usize = 200;

fn long() -> String {
    "a".repeat(12_000)
}

fn indexes() -> String {
    "::: index\n:::\n\n".repeat(INDEXES)
}

fn render(source: &str, opts: &RenderOptions) -> (usize, usize) {
    let mut host = Carve::new();
    host.register(extensions::index(IndexOptions::default()))
        .unwrap();
    let html = host.render(source, opts).unwrap();
    (html.len(), html.matches("href=\"#idx-").count())
}

/// `term` and `definitions` with a long value in place of each `@`, and the indexes.
fn render_term(term: &str, definitions: &str, opts: &RenderOptions) -> (usize, usize) {
    let source = format!(":index[{term}]\n\n{definitions}\n\n").replace('@', &long());
    render(&(source + &indexes()), opts)
}

fn assert_bounded((bytes, links): (usize, usize), what: &str) {
    assert!(
        (900_000..1_150_000).contains(&bytes) && links < INDEXES,
        "{what}: {bytes} bytes, {links} links"
    );
}

#[test]
fn a_destination_counts_under_the_policy_of_the_render() {
    let mut opts = RenderOptions::default();
    opts.url_policy = UrlPolicy::Deny(vec!["bar".into()]);
    for term in ["[a](javascript:@)", "![a](javascript:@)"] {
        assert_bounded(render_term(term, "", &opts), term);
    }
    opts.url_policy = UrlPolicy::Deny(vec!["foo".into()]);
    for term in ["[a](foo:@)", "![a](foo:@)", "[a][r]"] {
        let (bytes, links) = render_term(term, "[r]: foo:@", &opts);
        assert_eq!(links, INDEXES, "{term}: {bytes} bytes");
    }
}

#[test]
fn the_carriers_of_a_roundtrip_render_count() {
    let mut opts = RenderOptions::default();
    opts.roundtrip = true;
    for (term, definition) in [
        ("[a][@]", "[@]: /u"),
        ("[@][]", "[@]: /u"),
        ("![a][@]", "[@]: /u"),
        ("[a][r]", "[r]: /u {title=@}"),
        ("[a][r]", "[r]: /u {.@}"),
        ("[a][r]", "[r]: /u {#@}"),
        ("[a][r]", "[r]: /u {:@}"),
        ("[a][r]{title=x}", "[r]: /u {title=@}"),
        ("a[^@]", "[^@]: note"),
        ("`@`{=html}", ""),
        (&"[r][] ".repeat(200), "[r]: /u"),
        (&format!("a[^n]{{title='{}'}}", "\"".repeat(6_000)), ""),
    ] {
        assert_bounded(
            render_term(term, definition, &opts),
            &format!("{term} {definition}"),
        );
    }
}

#[test]
fn what_gives_no_plain_text_counts() {
    let opts = RenderOptions::default();
    for term in ["`@`{=html}", "a^[@]", ":@:", "[x^[y [z](/@)]](/u)"] {
        assert_bounded(render_term(term, "", &opts), term);
    }
    let mut deny = RenderOptions::default();
    deny.url_policy = UrlPolicy::Deny(vec!["foo".into()]);
    let undefined = "a[^n]{ping=foo:@}";
    assert_bounded(render_term(undefined, "", &deny), undefined);
    let (_, links) = render_term("a`@`{=latex}", "", &opts);
    assert_eq!(links, INDEXES);
}

#[test]
fn what_the_render_writes_shorter_counts_shorter() {
    let mut opts = RenderOptions::default();
    opts.raw_html = true;
    let raw = format!("`{}`{{=html}}", "&".repeat(4_000));
    assert_eq!(render_term(&raw, "", &opts).1, INDEXES);

    let mut opts = RenderOptions::default();
    opts.url_policy = UrlPolicy::Deny(vec!["foo".into()]);
    let (_, links) = render_term("[a][r]", "[r]: /u {ping=foo:@}", &opts);
    assert_eq!(links, INDEXES);
}

fn with_child(child: String) -> RenderOptions {
    let mut opts = RenderOptions::default();
    opts.includes = Some(Includes::new(Arc::new(move |request: &Request<'_>| {
        if request.path == "child.crv" {
            Ok(IncludeAnswer::new(
                child.clone().into_bytes(),
                "child.crv".to_string(),
            ))
        } else {
            Err(Cause::NotFound)
        }
    })));
    opts
}

/// C2-N-054: the entry resolves in the file of the index, not in that of its term.
#[test]
fn an_entry_counts_the_definition_of_the_file_of_the_index() {
    let (long, indexes) = (long(), indexes());
    let far = format!("[r]: /u {{title={long}}}\n\n");
    let near = "[r]: /u\n\n";
    let include = "{{ child.crv }}\n\n";
    let term = ":index[[a][r]]\n\n";

    let opts = with_child(format!("{term}{far}{indexes}"));
    assert_bounded(
        render(&format!("{near}{include}"), &opts),
        "both in the child",
    );
    let opts = with_child(format!("{far}{indexes}"));
    assert_bounded(
        render(&format!("{near}{term}{include}"), &opts),
        "index in the child",
    );
    let opts = with_child(format!("{term}{near}"));
    assert_bounded(
        render(&format!("{far}{include}{indexes}"), &opts),
        "index in the parent",
    );
    let opts = with_child(format!("{term}{indexes}"));
    assert_bounded(
        render(&format!("{far}{include}"), &opts),
        "defined around the child",
    );

    let opts = with_child(format!("{term}{far}"));
    let (_, links) = render(&format!("{near}{include}{indexes}"), &opts);
    assert_eq!(
        links, INDEXES,
        "a definition of the child is not written in the parent"
    );
}

/// The definition decides the attributes of a reference too (C2-H-141).
#[test]
fn a_reference_takes_the_attributes_of_its_file() {
    let opts = with_child("[a][r]\n\n[r]: /child {title=child}\n".into());
    let html = Carve::new()
        .render("[r]: /root {title=root}\n\n{{ child.crv }}\n", &opts)
        .unwrap();
    assert_eq!(html, "<p><a href=\"/child\" title=\"child\">a</a></p>");
}
