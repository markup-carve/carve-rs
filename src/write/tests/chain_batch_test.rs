use super::*;
use crate::api::{Carve, ImportFormat, ImportOptions, LossOptions};

/// carve-rs#5047: a bracket run and `lines` reference-like lines, imported from Markdown.
fn import(lines: usize) -> Result<(String, usize), Box<dyn std::error::Error>> {
    let src = format!("{}{}", "[".repeat(400), "[a *[a][]*[x]: /u\n".repeat(lines));
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let out = Carve::new().import_from(
        &src,
        ImportFormat::Markdown,
        &ImportOptions::default(),
        &LossOptions::default(),
    )?;
    assert!(out.diagnostics.is_empty());
    Ok((
        out.source,
        REPAIR_PARSES.with(std::cell::Cell::get) - before,
    ))
}

#[test]
fn repeating_escape_chains_take_fewer_parses_than_lines() -> Result<(), Box<dyn std::error::Error>>
{
    for lines in [100, 200] {
        let (source, parses) = import(lines)?;
        // Each line still escapes its opening bracket and its slash, one round each before the batch.
        assert_eq!(source.matches("\\[a /").count(), lines);
        assert!(
            parses < lines,
            "{parses} read-back parses for {lines} lines"
        );
    }
    Ok(())
}
