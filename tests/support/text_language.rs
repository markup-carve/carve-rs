//! The language of a text in the writer.
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};

/// C2-W-117: a text with a language writes as without it, and only its field is lost. Returns the source.
pub fn check_language(nodes: &str) -> Result<String, Error> {
    let write = |nodes: &str| -> Result<(String, Vec<String>), Error> {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{nodes}]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        let losses = result
            .diagnostics
            .iter()
            .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")));
        Ok((result.source, losses.collect()))
    };
    let (source, mut losses) = write(nodes)?;
    let (plain, others) = write(&nodes.replace(r#","lang":"fr""#, ""))?;
    assert_eq!(source, plain, "{nodes}");
    let own = losses.iter().position(|loss| {
        loss.starts_with("field-unspellable /children/0/") && loss.ends_with("/lang")
    });
    let own = own.expect("the loss of the language");
    losses.remove(own);
    assert_eq!(losses, others, "{nodes}");
    Ok(source)
}
