use super::*;
use crate::api::{Carve, ImportFormat, ImportOptions, LossOptions};

/// carve#6474: `n` brackets, a link and a pipe, a line break, `| x |` and `n` brackets more.
fn brackets(n: usize) -> String {
    let run = "[".repeat(n);
    format!("{run}x [[t](/v)]|\n| x |{run}a\n")
}

fn import(
    src: &str,
    format: ImportFormat,
) -> Result<(String, usize, usize), Box<dyn std::error::Error>> {
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let out = Carve::new().import_from(
        src,
        format,
        &ImportOptions::default(),
        &LossOptions::default(),
    )?;
    let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
    Ok((out.source, out.diagnostics.len(), parses))
}

#[test]
fn bracket_runs_past_the_depth_cap_take_a_few_rounds() -> Result<(), Box<dyn std::error::Error>> {
    for format in [ImportFormat::Markdown, ImportFormat::Djot] {
        assert_eq!(import(&brackets(8), format)?.0, brackets(8));
        for n in [400, 1600] {
            let (source, losses, parses) = import(&brackets(n), format)?;
            assert_eq!(losses, 0);
            assert!(parses < 40, "{parses} read-back parses at n = {n}");
            // The run keeps its first bracket and those from the depth cap on escaped, as one round each did.
            let first = source.lines().next().unwrap_or("");
            assert!(first.starts_with("\\[["));
            assert!(first.ends_with("x \\[[t](/v)]|"));
        }
        let (source, losses, _) = import(&brackets(4000), format)?;
        assert_eq!(losses, 0);
        assert!(source.contains("[t](/v)]|"));
    }
    Ok(())
}
