//! GFM notes that an escaped pipe of a table cell calls, with label characters
//! that comrak refuses or percent-encodes.

use carve::api::{Carve, Error, Fidelity, ImportFormat, ImportOptions};

type Outcome = Result<(), Error>;

fn gfm(input: &str) -> Result<String, Error> {
    let options = ImportOptions::new(ImportFormat::Gfm);
    Ok(Carve::new().import_document(input, &options)?.source)
}

#[test]
fn a_label_with_a_space_is_a_note_next_to_its_encoded_spelling() -> Outcome {
    let input = "[^long label%7Cb]: Z.\n\n[^long label|b]: Note.\n\n\
                 | T[^long label\\|b] [^long label%7Cb] |\n|---|\n";
    let expected = "|= T[^long%20label%7Cb] [\\^long label%7Cb](Z.) |\n\n\
                    [^long%20label%7Cb]: Note.\n";
    assert_eq!(gfm(input)?, expected);
    Ok(())
}

#[test]
fn a_non_ascii_label_and_its_encoded_spelling_keep_two_keys() -> Outcome {
    let input = "[^café%7Cb]: Z.\n\n[^café|b]: Note.\n\n| T[^café\\|b] [^café%7Cb] |\n|---|\n";
    let expected = "|= T[^caf%C3%A9%7Cb] [^café%7Cb] |\n\n\
                    [^café%7Cb]: Z.\n\n[^caf%C3%A9%7Cb]: Note.\n";
    assert_eq!(gfm(input)?, expected);
    Ok(())
}

#[test]
fn a_third_note_takes_a_number_when_both_spellings_are_taken() -> Outcome {
    let input = "[^a%7Cb]: Enc.\n\n[^a|b]: Bare.\n\n[^a\\|b]: Esc.\n\n\
                 | T[^a\\|b] [^a%7Cb] |\n|---|\n";
    let expected = "|= T[^a%7Cb-2] [^a%7Cb] |\n\n\
                    [^a%7Cb]: Enc.\n\n[^a%7Cb-2]: Bare.\n\n[^a\\|b]: Esc.\n";
    assert_eq!(gfm(input)?, expected);
    Ok(())
}

#[test]
fn an_encoded_label_outside_tables_keeps_its_spelling() -> Outcome {
    let input = "x[^café%7Cb]\n\n[^café%7Cb]: Z.\n";
    assert_eq!(gfm(input)?, input);
    Ok(())
}

#[test]
fn calls_outside_the_table_follow_and_other_text_stays() -> Outcome {
    let input = "Out[^l b|b] `[^l b|b]` <b title=\"[^l b|b]\">y</b> \\[^l b|b]\n\n\
                 [^l b|b]: Note.\n\n[^l b|b]: Repeat.\n\n| T[^l b\\|b] |\n|---|\n\n\
                 ```\n[^l b|b]\n```\n";
    let expected = "Out[^l%20b%7Cb] `[^l b|b]` *y*{title=\"[^l b|b]\"} \\[^l b|b]\n\n\
                    |= T[^l%20b%7Cb] |\n\n```\n[^l b|b]\n```\n\n[^l%20b%7Cb]: Note.\n";
    assert_eq!(gfm(input)?, expected);
    Ok(())
}

#[test]
fn a_table_in_the_note_keeps_the_label_encoded() -> Outcome {
    let input = "[^x%7Cy|b]: | T |\n    |---|\n    | c |\n\n| T[^x%7Cy\\|b] |\n|---|\n";
    let expected = "|= T[^x%257Cy%7Cb] |\n\n[^x%257Cy%7Cb]: |= T |\n  | c |\n";
    assert_eq!(gfm(input)?, expected);
    Ok(())
}

#[test]
fn an_item_paragraph_that_looks_like_a_definition_stays_text() -> Outcome {
    let input = "- [^l b|c]: Item text.\n\n  | T[^l b\\|c] |\n  |---|\n";
    let expected = "- \\[^l b|c]: Item text.\n\n  |= T\\[^l b\\|c] |\n";
    assert_eq!(gfm(input)?, expected);
    Ok(())
}

#[test]
fn an_indented_paragraph_line_is_no_definition() -> Outcome {
    let input = "Para\n    [^l b|c]: fake\n\n| T[^l b\\|c] |\n|---|\n\n[^l b\\|c]: Real.\n";
    let expected = "Para\n\\[^l b|c]: fake\n\n|= T[^l b\\|c] |\n\n[^l b\\|c]: Real.\n";
    assert_eq!(gfm(input)?, expected);
    Ok(())
}

#[test]
fn a_definition_line_inside_a_code_span_stays_code() -> Outcome {
    let input = "`start\n[^a b|c]: literal\nend`\n\n[^a b|c]: Real.\n\n| T[^a b\\|c] |\n|---|\n";
    let expected = "`start [^a b|c]: literal end`\n\n|= T[^a%20b%7Cc] |\n\n[^a%20b%7Cc]: Real.\n";
    assert_eq!(gfm(input)?, expected);
    Ok(())
}

#[test]
fn a_call_in_a_link_that_is_none_follows() -> Outcome {
    let input = "[x](bad url [^a|b]) [y](u[^a|b])\n\n[^a|b]: Note.\n\n| T[^a\\|b] |\n|---|\n";
    let expected = "[x](bad url [^a%7Cb]) [y](u[^a|b])\n\n|= T[^a%7Cb] |\n\n[^a%7Cb]: Note.\n";
    assert_eq!(gfm(input)?, expected);
    Ok(())
}

#[test]
fn an_escaped_opener_in_a_cell_is_no_call() -> Outcome {
    let input = "[^a|b]: Note.\n\n| T\\[^a\\|b] |\n|---|\n";
    assert_eq!(gfm(input)?, "|= T\\[^a\\|b] |\n\n[^a|b]: Note.\n");
    Ok(())
}

#[test]
fn a_call_is_assessed_under_its_imported_label() -> Outcome {
    let input = "[x](javascript:1)\n\n[^l b|b]: Note.\n\n| T[^l b\\|b] |\n|---|\n";
    let options = ImportOptions::new(ImportFormat::Gfm);
    let imported = Carve::new().import_document(input, &options)?;
    let call = imported
        .diagnostics
        .iter()
        .find(|entry| entry.foreign_type.as_deref() == Some("gfmFootnoteCall"));
    assert_eq!(
        call.and_then(|entry| entry.assessment.as_ref())
            .map(|assessment| &assessment.fidelity),
        Some(&Fidelity::Preserved)
    );
    Ok(())
}
