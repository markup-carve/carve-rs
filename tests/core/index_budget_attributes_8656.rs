//! carve#8656 point 3: repeated indexes share one output budget, and the
//! attributes of a term count toward it as they are written.
use carve::api::extensions::{self, IndexOptions};
use carve::api::{Carve, RenderOptions};

/// `term` and `definitions` with `long` in place of each `@`.
fn render_with(term: &str, definitions: &str, long: &str) -> String {
    render_source(&format!(":index[{term}]\n\n{definitions}\n").replace('@', long))
}

fn render(term: &str) -> String {
    render_source(&format!(":index[{term}]\n"))
}

fn render_source(entry: &str) -> String {
    let mut host = Carve::new();
    host.register(extensions::index(IndexOptions::default()))
        .unwrap();
    let source = format!("{entry}{}", "\n::: index\n:::\n".repeat(200));
    host.render(&source, &RenderOptions::default()).unwrap()
}

#[test]
fn the_attributes_of_a_term_count_toward_the_budget() {
    let long = "v".repeat(12_000);
    for term in [":foo[a]", "[a]", "/a/"] {
        let html = render(&format!("{term}{{data-v={long}}}"));
        assert!(html.len() < 1_050_000, "{term}: {}", html.len());
        assert!(html.len() > 900_000, "{term}: {}", html.len());
    }
}

#[test]
fn an_attribute_counts_as_written_and_a_dropped_one_not_at_all() {
    let escaped = render(&format!("[a]{{data-v=\"{}\"}}", "&".repeat(12_000)));
    assert!(escaped.len() < 1_100_000, "{}", escaped.len());
    let dropped = render(&format!("[a]{{data-marker={}}}", "v".repeat(12_000)));
    assert_eq!(dropped.matches("class=\"index-backref\"").count(), 200);
}

/// carve#8682 point 1: the language shorthand is written as `lang`, whatever node carries it.
#[test]
fn a_language_shorthand_counts_as_a_lang_pair_does() {
    let long = "l".repeat(12_000);
    let pair = render(&format!("[a]{{lang={long}}}"));
    assert_eq!(render(&format!("[a]{{:{long}}}")), pair);
    for term in [":foo[a]", "`a`", "/a/"] {
        let html = render(&format!("{term}{{:{long}}}"));
        assert!(
            (900_000..1_050_000).contains(&html.len()),
            "{term}: {}",
            html.len()
        );
    }
}

/// carve#8682 point 2: a pair that another attribute of the element replaces is not written.
#[test]
fn a_replaced_pair_is_not_counted() {
    let long = "v".repeat(12_000);
    for term in [
        format!("[a](/u){{href={long}}}"),
        format!("[a](/u \"t\"){{title={long}}}"),
        format!("![a](/u){{src={long} alt={long}}}"),
        format!("[a]{{lang={long} :de}}"),
        format!("[a]{{kbd={long}}}"),
    ] {
        let html = render(&term);
        assert_eq!(
            html.matches("class=\"index-backref\"").count(),
            200,
            "{term:.20}"
        );
        assert!(!html.contains(&long), "{term:.20}");
    }
    let title = render(&format!("[a](/u){{title={long}}}"));
    assert!(title.len() < 1_050_000, "{}", title.len());
}

/// A reference without a target is written as its source, so its attribute block counts.
#[test]
fn an_unresolved_reference_counts_its_attribute_block() {
    let long = "v".repeat(12_000);
    for term in [
        format!("![a][missing]{{src={long}}}"),
        format!("[a][missing]{{href={long}}}"),
    ] {
        let html = render(&term);
        assert!(html.len() < 4_000_000, "{term:.20}: {}", html.len());
        assert!(html.matches("class=\"index-backref\"").count() < 200);
    }
}

/// carve#8721 point 1: the destination, the title and what a definition adds are written with each index.
#[test]
fn a_destination_and_a_title_count_toward_the_budget() {
    let long = "a".repeat(12_000);
    for term in [
        "[a](/@)",
        "![a](/@)",
        "[a](/u \"@\")",
        "![a](/u \"@\")",
        "<https://e.x/@>",
        "[a][r]",
        "[a][t]",
        "[a][d]",
        "</#@>",
        "[a][@]",
        "[a [b][@]](/u)",
        "[a][i]",
        "[a][missing]{title=javascript:@}",
        "[a][k]{.@}",
        "[@][]",
    ] {
        let html = render_with(
            term,
            "[r]: /@\n\n[t]: /u \"@\"\n\n[d]: /u {title=@}\n\n[i]: /u {#@}\n\n[k]: /u {.@}",
            &long,
        );
        assert!(
            (900_000..1_100_000).contains(&html.len()),
            "{term}: {}",
            html.len()
        );
        assert!(
            html.matches("class=\"index-backref\"").count() < 200,
            "{term}"
        );
    }
}

#[test]
fn a_destination_that_is_not_written_is_not_counted() {
    let long = "a".repeat(12_000);
    for term in [
        "[a](/u \"t\"){title=@}",
        "[a [b](/@)](/u)",
        "[a](javascript:@)",
    ] {
        let html = render_with(term, "", &long);
        assert_eq!(
            html.matches("class=\"index-backref\"").count(),
            200,
            "{term}"
        );
    }
}
