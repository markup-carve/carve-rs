//! C2-H-201: the `derived-text-budget` loss names the budget and the first node that did not fit.

use carve::api::{self, RenderOptions, TreeReadOptions};

const MESSAGE: &str = "Wrote an abbreviation or a cross-reference in its plain form: \
                       the derived text of this render reached its budget of 1000000 bytes";

fn budget_loss(rendered: &carve::Rendered) -> &carve::diagnostic::Diagnostic {
    rendered
        .diagnostics
        .iter()
        .find(|d| d.code == "derived-text-budget")
        .expect("derived-text-budget")
}

/// A heading of 1,000 `H` and 2,000 references to it; the 1,000th does not fit.
fn xref_source() -> String {
    format!(
        "{{#h}}\n= {}\n\n{}\n",
        "H".repeat(1000),
        "</#h> ".repeat(2000).trim_end()
    )
}

#[test]
fn a_cross_reference_past_the_budget_is_named_with_the_budget() {
    let rendered = carve::render_with_diagnostics(&xref_source(), &RenderOptions::default());
    let loss = budget_loss(&rendered);
    assert_eq!(loss.message, MESSAGE);
    let pos = loss.pos.expect("position");
    assert_eq!((pos.start_line, pos.start_column), (4, 6001));
}

#[test]
fn an_abbreviation_past_the_budget_is_named_with_the_budget() {
    let source = format!(
        "*[HT]: {}\n\n{}\n",
        "X".repeat(10_000),
        "HT ".repeat(150).trim_end()
    );
    let rendered = carve::render_with_diagnostics(&source, &RenderOptions::default());
    let loss = budget_loss(&rendered);
    assert_eq!(loss.message, MESSAGE);
    let pos = loss.pos.expect("position");
    assert_eq!((pos.start_line, pos.start_column), (3, 301));
}

#[test]
fn a_supplied_tree_names_the_budget() {
    let opts = RenderOptions::default();
    let tree = api::decode_tree(
        &carve::tree_json(&xref_source(), &opts),
        &TreeReadOptions::default(),
    )
    .expect("tree");
    let rendered = api::render_tree_with_diagnostics(&tree, &opts).expect("renders");
    let loss = rendered
        .diagnostics
        .iter()
        .find(|d| d.code.as_str() == "derived-text-budget")
        .expect("derived-text-budget");
    assert_eq!(loss.message, MESSAGE);
}

#[test]
fn a_loss_in_an_included_file_names_the_file_and_its_include_chain() {
    use carve::include::{Cause, Includes, Request};
    let body = format!(
        "*[HT]: {}\n\n{}\n",
        "X".repeat(10_000),
        "HT ".repeat(150).trim_end()
    );
    let mut opts = RenderOptions::default();
    opts.includes = Some(Includes::new(std::sync::Arc::new(
        move |request: &Request<'_>| {
            ((request.path == "b.crv")
                .then(|| (body.as_bytes().to_vec(), "b.crv".to_string()))
                .ok_or(Cause::NotFound))
            .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
        },
    )));
    let rendered = api::render_with_diagnostics("{{ b.crv }}\n", &opts).expect("renders");
    let loss = rendered
        .diagnostics
        .iter()
        .find(|d| d.code.as_str() == "derived-text-budget")
        .expect("derived-text-budget");
    let entry = serde_json::to_value(loss).expect("entry");
    assert_eq!(entry["message"], MESSAGE);
    assert_eq!(entry["file"], "b.crv");
    assert_eq!(
        entry["includedBy"],
        serde_json::json!([{"range": {"startOffset": 0, "endOffset": 11}}])
    );
}
