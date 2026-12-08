use super::*;

#[test]
fn djot_reference_lines_take_bounded_readbacks() -> Result<(), Box<dyn std::error::Error>> {
    use crate::api::{Carve, ImportFormat, ImportOptions, LossOptions};

    for lines in [400, 800] {
        let source = "[a [a][][x]: /u\n".repeat(lines);
        let before = REPAIR_PARSES.with(std::cell::Cell::get);
        Carve::new().import_from(
            &source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )?;
        let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
        assert!(parses < 80, "{lines} lines took {parses} readbacks");
    }
    Ok(())
}

#[test]
fn dense_superscripts_need_only_a_few_rounds() -> Result<(), Box<dyn std::error::Error>> {
    let mut de = serde_json::Deserializer::from_str(include_str!(
        "../../../spec-conformance/clause-cases.json"
    ));
    de.disable_recursion_limit();
    let cases: Value = serde::Deserialize::deserialize(&mut de)?;
    let case = cases
        .get("cases")
        .and_then(Value::as_array)
        .and_then(|cases| {
            cases
                .iter()
                .find(|c| c.get("id").and_then(Value::as_str) == Some("CC-1566"))
        })
        .ok_or("CC-1566")?;
    let source = case.get("input").and_then(Value::as_str).ok_or("source")?;
    let expected = case
        .get("expected")
        .and_then(|value| value.get("carve"))
        .and_then(Value::as_str)
        .ok_or("output")?;
    let tree = parse_plain(source).ok_or("parsed source")?;
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let (output, losses) = format_tree(&tree, Some(source), &Settings::default());
    let rounds = REPAIR_PARSES.with(std::cell::Cell::get) - before;
    assert_eq!(output, expected);
    assert!(losses.is_empty());
    // This paragraph nests to the inline depth cap. Its repair rounds may
    // follow that depth, but no longer one round per escaped byte.
    assert!(rounds <= 200, "{rounds} read-back parses for one paragraph");
    Ok(())
}

#[test]
fn alike_superscript_units_share_their_probes() -> Result<(), Box<dyn std::error::Error>> {
    // carve-rs#4849: each unit probed its own copy of the same inlines, about 45 parses per unit.
    let src = format!("{}\n", "{^\\{^^} ".repeat(128));
    let tree = parse_plain(&src).ok_or("parsed source")?;
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let (output, losses) = format_tree(&tree, Some(&src), &Settings::default());
    let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
    assert!(losses.is_empty());
    assert!(parses < 200, "{parses} read-back parses for 128 units");
    let again = parse_plain(&output).ok_or("parsed output")?;
    assert!(node::trees_equal(V::Json(&tree), V::Json(&again)));
    Ok(())
}

#[test]
fn nested_links_take_a_few_repair_parses() -> Result<(), Box<dyn std::error::Error>> {
    // carve#6411: the probe rounds escape by kind (C2-W-088), not one escape per parse.
    for n in [146, 584] {
        let src = format!("{}^*[*x](u){}\n", "^*[*[[*".repeat(n), "^]]](u)".repeat(n));
        let tree = parse_plain(&src).ok_or("parsed source")?;
        let before = REPAIR_PARSES.with(std::cell::Cell::get);
        let (output, losses) = format_tree(&tree, Some(&src), &Settings::default());
        let rounds = REPAIR_PARSES.with(std::cell::Cell::get) - before;
        assert!(losses.is_empty());
        assert!(rounds < 20, "{rounds} read-back parses at n = {n}");
        let again = parse_plain(&output).ok_or("parsed output")?;
        assert_eq!(
            format_tree(&again, Some(&output), &Settings::default()).0,
            output
        );
    }
    Ok(())
}
