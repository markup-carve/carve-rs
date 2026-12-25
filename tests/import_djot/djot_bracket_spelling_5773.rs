//! Djot bracket text keeps the reference writer spelling.

use crate::written_source::written_as;
use carve::api::{self, ImportFormat, ImportOptions};

fn imported(input: &str) -> String {
    api::import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import")
        .source
}

fn check(written: &str, expected: &str) {
    assert_eq!(written_as(written, expected), expected);
}

#[test]
fn link_bracket_variant_keeps_its_readable_spelling() {
    assert_eq!(
        imported("#  z\\[{#x}[l](u)]{#x}][\\]\n"),
        "= [z\\[]{#x}[l](u)[\\]]{#x}]\\[]\n"
    );
}

#[test]
fn image_bracket_variant_keeps_its_readable_spelling() {
    assert_eq!(
        imported("- [][![i](p)\\]]\\]][[]\n"),
        "- \\[]\\[!\\[i](p)]]]]\\[[]\n"
    );
}

#[test]
fn nested_destination_keeps_verbatim_backslash() {
    check(
        &imported("[a][`b\\*c`[l](u)]\n"),
        "\\[a]\\[\\`b\\\\*c\\`\\[l](u)]\n",
    );
}

#[test]
fn nested_destination_keeps_literal_backslashes() {
    check(&imported("[a][[l](u\\)v)]\n"), "\\[a]\\[\\[l](u\\\\)v)]\n");
    check(&imported("[a][[l](u\\*v)]\n"), "\\[a]\\[\\[l](u\\\\*v)]\n");
    check(
        &imported("[a][[l](u) x\\ y]\n"),
        "\\[a]\\[\\[l](u) x\\\\ y]\n",
    );
}

#[test]
fn nested_destination_keeps_first_label_markup() {
    check(&imported("[*a*][[l](u)]\n"), "\\[*a*]\\[\\[l](u)]\n");
}

#[test]
fn nested_image_reference_keeps_plain_alt_text() {
    check(&imported("![*a*][[l](u)]\n"), "!\\[a]\\[\\[l](u)]\n");
    check(&imported("![`a`][[l](u)]\n"), "!\\[a]\\[\\[l](u)]\n");
}

#[test]
fn nested_destination_keeps_enclosing_reference_key() {
    check(
        &imported("[[a][[l](u)] y][k]\n\n[k]: outer\n"),
        "[\\[a\\]\\[\\[l\\](u)\\] y][k]\n\n[k]: outer\n",
    );
}
