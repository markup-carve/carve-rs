//! carve#8840: the HTML import stops parsing once its tree is certain to exceed the depth limit, since html5ever
//! walks its open elements for each block start tag. An input the import accepts is still parsed to its end.

use carve::api::{self, Error, ImportOptions};

const REFUSED: &str = "Foreign input exceeds the engine tree depth limit of 616";

fn import(html: &str, max_nodes: Option<usize>, max_depth: Option<usize>) -> Result<String, Error> {
    let options = {
        let mut value = ImportOptions::default();
        value.max_nodes = max_nodes;
        value.max_depth = max_depth;
        value
    };
    api::Carve::default()
        .import_document(html, &options)
        .map(|imported| imported.source)
}

fn assert_refused(html: &str) {
    let error = import(html, None, None).unwrap_err().to_string();
    assert!(error.contains(REFUSED), "{error}");
}

/// Parsed to the end, each of these takes minutes or runs out of memory.
#[test]
fn deep_nesting_is_refused_early() {
    let paragraphs = (0..20_000).fold(String::new(), |all, at| {
        all + &format!("<p><b id=\"{at}\">x")
    });
    let document = format!("<!doctype html><title>t</title>{}", "<div>".repeat(100_000));
    for input in [
        "<div>".repeat(100_000),
        format!("<b>{}", "<div>".repeat(100_000)),
        "<ul><li>".repeat(50_000),
        "<table><tr><td>".repeat(30_000),
        "<a href=\"x\"><div>".repeat(50_000),
        paragraphs,
        document,
    ] {
        assert_refused(&format!("{input}<img src=\"g.png\">"));
    }
}

#[test]
fn a_caller_limit_is_named_before_the_engine_limit() {
    let deep = format!("<!doctype html>{}", "<div>".repeat(20_000));
    for (nodes, depth) in [(None, Some(5)), (None, Some(616)), (Some(100), None)] {
        assert!(matches!(
            import(&deep, nodes, depth),
            Err(Error::ImportLimit { .. })
        ));
    }
}

#[test]
fn a_tree_that_a_later_token_makes_shallower_is_accepted() {
    // `</b>` moves the blocks out of the spans.
    let chain = format!("<b>{}<div>{}", "<span>".repeat(600), "<span>".repeat(100));
    let source = import(&format!("{chain}x</b>"), None, None).unwrap();
    assert!(source.contains('x'), "{source}");
    assert_refused(&format!("{chain}x"));
    // A frameset replaces the body of a document.
    let blocks = "<div>".repeat(700);
    let source = import(&format!("<!doctype html>{blocks}<FrameSet>"), None, None).unwrap();
    assert_eq!(source, "\n");
    assert_refused(&format!("{blocks}<frameset>"));
    // The white space before it opens the elements that pass the limit.
    let bold = (0..610).fold(String::new(), |bold, at| bold + &format!("<b id=\"{at}\">"));
    let blocks = "<div>".repeat(100);
    let source = import(
        &format!(
            "<!doctype html><p>{bold}</p>{blocks} <frameset></frameset><noframes>hello</noframes>"
        ),
        None,
        None,
    )
    .unwrap();
    assert_eq!(source, "[hello]{}\n");
}
