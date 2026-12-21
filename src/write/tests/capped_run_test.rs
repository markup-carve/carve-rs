use super::*;
use crate::api::{Carve, ImportFormat, ImportOptions};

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
    let out = Carve::new().import_document(src, &ImportOptions::new(format))?;
    let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
    Ok((out.source, out.diagnostics.len(), parses))
}

#[test]
fn bracket_runs_past_the_depth_cap_take_a_few_rounds() -> Result<(), Box<dyn std::error::Error>> {
    for format in [ImportFormat::Markdown, ImportFormat::Djot] {
        assert_eq!(
            import(&brackets(8), format)?.0,
            brackets(8).replace("| x |", "\\| x |")
        );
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

/// carve-rs#5816: a bracket run past the depth cap split by a space or a line, then a link, and the nightly fuzz shape
/// whose second run reaches the cap only across lines. The kind rescue walked them one bracket per parse.
#[test]
fn split_capped_runs_take_a_few_rescue_rounds() -> Result<(), Box<dyn std::error::Error>> {
    for (a, b) in [(150, 100), (300, 300), (1200, 100), (2000, 2000)] {
        let src = format!("{} {}[a](x)", "[".repeat(a), "[".repeat(b));
        let (source, _, parses) = import(&src, ImportFormat::Gfm)?;
        assert!(parses < 60, "{parses} read-back parses at {a} and {b}");
        // As the rounds stop: the first bracket and those from the depth cap on take the backslash.
        assert_eq!(source.matches("\\[").count(), a + b - 199, "at {a} and {b}");
        assert!(source.trim_end().ends_with("\\[[a](x)"));
    }
    let run = |n: usize| "[".repeat(n);
    let fuzz = format!(
        "{}\u{1}:: T\n: ![a](x.png){}\u{1}::{} T{}\n: {}![a](x.png{}){}",
        run(1131),
        run(3952),
        run(462),
        run(261),
        run(240),
        run(35),
        run(85)
    );
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let out = Carve::new().import_document(&fuzz, &ImportOptions::new(ImportFormat::Gfm))?;
    let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
    assert!(parses < 120, "{parses} read-back parses");
    let codes: Vec<_> = out
        .diagnostics
        .iter()
        .map(|entry| entry.code.as_str())
        .collect();
    assert!(!codes.contains(&"writer-refused"), "{codes:?}");
    assert!(!out.source.is_empty());
    Ok(())
}
