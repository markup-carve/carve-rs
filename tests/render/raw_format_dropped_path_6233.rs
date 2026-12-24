//! C2-T-020, C2-A-173: the `raw-format-dropped` loss of an HTML render names
//! the tree path of the raw node, block and inline (carve-rs#6233).

use carve::options::RenderOptions;

fn losses(input: &str) -> Vec<(String, Option<String>)> {
    let source = carve::render_with_diagnostics(input, &RenderOptions::default()).diagnostics;
    let tree = carve::parse(input).unwrap();
    let supplied = carve::render_tree_with_diagnostics(&tree, &RenderOptions::default())
        .unwrap()
        .diagnostics;
    let from_source: Vec<_> = source
        .iter()
        .filter(|d| d.channel == "render-loss")
        .map(|d| (d.code.to_string(), d.path.clone()))
        .collect();
    let from_tree: Vec<_> = supplied
        .iter()
        .filter(|d| d.channel == "render-loss")
        .map(|d| (d.code.to_string(), d.path.clone()))
        .collect();
    assert_eq!(from_source, from_tree);
    from_source
}

fn one(path: &str) -> Vec<(String, Option<String>)> {
    vec![("raw-format-dropped".to_string(), Some(path.to_string()))]
}

#[test]
fn block_raw_loss_names_its_path() {
    assert_eq!(losses("```=latex\nx\n```\n"), one("/children/0"));
}

#[test]
fn inline_raw_loss_names_its_path() {
    assert_eq!(losses("`x`{=latex}\n"), one("/children/0/children/0"));
}

#[test]
fn nested_raw_loss_names_its_path() {
    assert_eq!(
        losses("> a\n>\n> b *`x`{=tex}*\n"),
        one("/children/0/children/1/children/1/children/0")
    );
}
