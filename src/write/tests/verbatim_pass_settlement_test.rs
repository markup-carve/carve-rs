use super::*;

#[test]
fn cc_2323_ends_after_one_kind_round_when_verbatim_refs_read_back()
-> Result<(), Box<dyn std::error::Error>> {
    for lines in [113, 455, 910, 7281] {
        let source = "[a *[a][]*[x]: /u\n".repeat(lines);
        let before = REPAIR_PARSES.with(std::cell::Cell::get);
        let result = crate::api::Carve::new()
            .format_with_diagnostics(&source, &crate::api::FormatOptions::default())?;
        let comparisons = REPAIR_PARSES.with(std::cell::Cell::get) - before;
        assert!(
            result
                .diagnostics
                .iter()
                .all(|loss| loss.code != "writer-refused")
        );
        // C2-W-088 checks the bare, bulk, and reported-opener candidates.
        assert_eq!(
            comparisons,
            3,
            "{} bytes: bounded Stage B comparisons",
            source.len()
        );
    }
    Ok(())
}
