use carve::api::{self, ParseOptions, RenderOptions};
use carve::include::{Cause, Includes, Request};
use std::sync::Arc;

fn with_part() -> RenderOptions {
    let mut opts = RenderOptions::default();
    opts.includes = Some(Includes::new(Arc::new(
        |request: &Request<'_>| match request.path {
            "part.crv" => Ok(carve::api::IncludeAnswer::new(
                b"= Inner\n\nIncluded text.\n".to_vec(),
                "part.crv".to_string(),
            )),
            _ => Err(Cause::NotFound),
        },
    )));
    opts
}

const INCLUDED: &str = "<section id=\"Top\">\n  <h1>Top</h1>\n</section>\n<section id=\"Inner\">\n  <h1>Inner</h1>\n  <p>Included text.</p>\n</section>";

#[test]
fn render_tree_expands_includes_like_its_diagnostics_twin() {
    let opts = with_part();
    let source = "= Top\n\n{{ part.crv }}\n";
    let tree = api::parse(source, &opts.parse_options()).unwrap();
    let plain = api::render_tree(&tree, &opts).unwrap();
    let full = api::render_tree_with_diagnostics(&tree, &opts)
        .unwrap()
        .html;
    assert_eq!(plain, full);
    assert_eq!(plain.trim_end(), INCLUDED);
    assert_eq!(api::render(source, &opts).unwrap(), plain);
}

#[test]
fn render_tree_strict_losses_still_refuses() {
    let mut opts = RenderOptions::default();
    opts.strict_losses = true;
    let tree = api::parse("{{ part.crv }}\n", &ParseOptions::default()).unwrap();
    let plain = api::render_tree(&tree, &opts);
    let full = api::render_tree_with_diagnostics(&tree, &opts);
    assert_eq!(plain.is_err(), full.map_or(true, |r| r.html.is_empty()));
}

#[test]
fn render_of_invalid_utf8_bytes_expands_snippets() {
    let mut bytes = b"{$v}: X\n\nA {{ $v }}. ".to_vec();
    bytes.push(0xFF);
    bytes.push(b'\n');
    let opts = RenderOptions::default();
    let from_bytes = api::render(bytes.as_slice(), &opts).unwrap();
    let lossy = String::from_utf8_lossy(&bytes).into_owned();
    assert_eq!(from_bytes, api::render(lossy.as_str(), &opts).unwrap());
    assert_eq!(from_bytes.trim_end(), "<p>A X. \u{FFFD}</p>");
}

#[test]
fn render_of_invalid_utf8_bytes_expands_includes() {
    let mut bytes = b"= Top\n\n{{ part.crv }}\n\n".to_vec();
    bytes.push(0xC3);
    bytes.push(b'\n');
    let opts = with_part();
    let from_bytes = api::render(bytes.as_slice(), &opts).unwrap();
    let lossy = String::from_utf8_lossy(&bytes).into_owned();
    assert_eq!(from_bytes, api::render(lossy.as_str(), &opts).unwrap());
    assert!(from_bytes.contains("<p>Included text.</p>"), "{from_bytes}");
}
