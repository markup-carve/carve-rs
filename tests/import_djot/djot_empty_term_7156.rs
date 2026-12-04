//! carve#7156: through the hub an empty Djot term keeps an empty line comment,
//! so it is written `:: %%`; HTML input keeps C2-M-069.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn import(input: &str, from: ImportFormat) -> carve::api::Imported {
    Carve::new()
        .import_from(
            input,
            from,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
}

#[test]
fn an_empty_djot_term_is_an_empty_line_comment() {
    let result = import(": ```\n  ok\n  ```\n", ImportFormat::Djot);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(result.source, ":: %%\n: ```\n  ok\n  ```\n");
    let html = Carve::new()
        .render_tree(&result.tree, &Options::default())
        .unwrap();
    assert_eq!(
        html,
        "<dl>\n  <dt></dt>\n  <dd>\n    <pre><code>ok\n</code></pre>\n  </dd>\n</dl>"
    );
}

#[test]
fn an_empty_term_after_an_entry_and_inside_a_quote() {
    let source = |input| import(input, ImportFormat::Djot).source;
    assert_eq!(
        source(": a\n\n  b\n\n: ```\n  x\n  ```\n"),
        ":: a\n: b\n:: %%\n: ```\n  x\n  ```\n"
    );
    assert_eq!(source("> : > q\n"), "> :: %%\n> : > q\n");
}

#[test]
fn an_empty_html_term_is_still_dropped() {
    let result = Carve::new().import_from(
        "<dl><dt></dt><dd>x</dd></dl>",
        ImportFormat::Html,
        &ImportOptions::default(),
        &LossOptions::default(),
    );
    assert!(result.is_err() || !result.unwrap().source.contains("%%"));
}
