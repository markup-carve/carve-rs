//! A flattened inline wrapper loses its structure, not the neighboring text.

use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};

fn losses(children: &str) -> Result<(String, Vec<String>), Error> {
    let source = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{children}]}}]}}"#
    );
    let tree = decode_tree(&source, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let losses = result
        .diagnostics
        .into_iter()
        .map(|d| format!("{} {}", d.code, d.path.unwrap_or_default()))
        .collect();
    Ok((result.source, losses))
}

#[test]
fn the_text_before_a_flattened_wrapper_survives() -> Result<(), Error> {
    let nodes = r#"{"type":"text","value":"a"},{"type":"small_caps","children":[{"type":"text","value":"c"},{"type":"code","value":"x"}]}"#;
    let (source, paths) = losses(nodes)?;
    assert_eq!(source, "ac`x`\n");
    assert_eq!(paths, ["structure-unspellable /children/0/children/1"]);
    Ok(())
}

#[test]
fn a_nested_run_keeps_each_independent_loss() -> Result<(), Error> {
    let nodes = r#"{"type":"span","children":[{"type":"text","value":"a\\"},{"type":"small_caps","children":[{"type":"text","value":"c"},{"type":"small_caps","children":[{"type":"code","value":"x"}]}]}]}"#;
    let (_, paths) = losses(nodes)?;
    assert_eq!(
        paths,
        [
            "structure-unspellable /children/0/children/0/children/1",
            "structure-unspellable /children/0/children/0/children/1/children/1",
        ]
    );
    Ok(())
}

#[test]
fn an_independent_direction_field_still_loses_its_spelling() -> Result<(), Error> {
    let nodes = r#"{"type":"text","value":"a","dir":"rtl"},{"type":"small_caps","children":[{"type":"text","value":"c"},{"type":"code","value":"x"}]}"#;
    let (_, paths) = losses(nodes)?;
    assert_eq!(
        paths,
        [
            "structure-unspellable /children/0/children/0",
            "structure-unspellable /children/0/children/1",
        ]
    );
    Ok(())
}
