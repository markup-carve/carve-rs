//! C2-H-201: the `derived-text-budget` loss names the budget and the first node that did not fit.

use carve::api::{self, Options, TreeReadOptions};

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
    let rendered = carve::render_with_diagnostics(&xref_source(), &Options::default());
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
    let rendered = carve::render_with_diagnostics(&source, &Options::default());
    let loss = budget_loss(&rendered);
    assert_eq!(loss.message, MESSAGE);
    let pos = loss.pos.expect("position");
    assert_eq!((pos.start_line, pos.start_column), (3, 301));
}

#[test]
fn a_supplied_tree_names_the_budget() {
    let opts = Options::default();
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
