//! C2-W-088 places authored source before kind rescue.

use carve::api::{Carve, Error, FormatOptions, ParseOptions, WriteOptions};

#[test]
fn speculative_braces_wait_for_the_source_at_every_depth() -> Result<(), Error> {
    let host = Carve::new();
    for prefix in ["", "> ", "> > ", "- ", "1. ", "= ", "*top* "] {
        for run in 2..=6 {
            let input = format!("{prefix}{{_a {}b_}}\n", r"\{".repeat(run));
            for normalize in [false, true] {
                let mut options = FormatOptions::default();
                options.normalize = normalize;
                let expected = if normalize {
                    input.replacen("1. ", ". ", 1)
                } else {
                    input.clone()
                };
                assert_eq!(host.format(&input, &options)?, expected);
            }
        }
    }
    Ok(())
}

#[test]
fn a_supplied_tree_still_uses_kind_rescue() -> Result<(), Error> {
    let host = Carve::new();
    let tree = host.parse("{_a \\{\\{b_}\n", &ParseOptions::default())?;
    let result = host.write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, "{_a {\\{b_}\n");
    assert!(result.diagnostics.is_empty());
    Ok(())
}
