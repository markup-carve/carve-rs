//! C2-N-098: the Markdown export writes `note_N` for a note label that GFM does not read as one of its own.

use carve::api::{self, Carve};
use carve::export::{self, ExportOptions, Target};
use carve::include::{Includes, Request};
use carve::options::{Profile, RenderOptions};
use std::sync::Arc;

fn export(target: Target, source: &str) -> String {
    let resolver = Arc::new(|request: &Request<'_>| {
        let text = b"b[^m n]\n\n[^m n]: B\n".to_vec();
        Ok(api::IncludeAnswer::new(text, request.path.to_string()))
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let tree = Carve::new()
        .parse(source, &options.parse_options())
        .unwrap();
    let written = export::export_to(target, &tree, &ExportOptions::default()).unwrap();
    assert!(written.diagnostics.is_empty(), "{source}");
    written.output
}

#[test]
fn a_label_that_gfm_does_not_read_is_replaced() {
    let cases = [
        ("[^a]: x\n\n[^A]: y\n", "[^a]: x\n[^note_1]: y\n"),
        (
            "a[^my note]\n\n[^my note]: hello\n",
            "a[^note_1]\n\n[^note_1]: hello\n",
        ),
        // The note that is referenced first keeps its label.
        (
            "x[^A] y[^a]\n\n[^a]: one\n\n[^A]: two\n",
            "x[^A] y[^note_1]\n\n[^note_1]: one\n[^A]: two\n",
        ),
        // The unused notes count behind the used ones.
        (
            "x[^A]\n\n[^a]: one\n\n[^b c]: two\n\n[^A]: three\n\n[^d e]: four\n",
            "x[^A]\n\n[^note_1]: one\n[^note_2]: two\n[^A]: three\n[^note_3]: four\n",
        ),
        (
            "x[^p q]\n\n[^a]: one\n\n[^A]: two\n\n[^p q]: see[^A]\n",
            "x[^note_1]\n\n[^note_2]: one\n[^A]: two\n[^note_1]: see[^A]\n",
        ),
        (
            "x[^ss] y[^ß]\n\n[^ß]: one\n\n[^ss]: two\n",
            "x[^ss] y[^note_1]\n\n[^note_1]: one\n[^ss]: two\n",
        ),
        // A label that stays starts like a generated one.
        (
            "x[^a b] y[^Note_1] z[^note2_2-2] n^[inline]\n\n[^a b]: 1\n\n[^Note_1]: 2\n\n[^note2_2-2]: 3\n",
            "x[^note3_1] y[^Note_1] z[^note2_2-2] n[^1]\n\n[^1]: inline\n[^note3_1]: 1\n[^Note_1]: 2\n[^note2_2-2]: 3\n",
        ),
        // A reference that finds no note stays text, also one with the label of a replaced note.
        (
            "A[^a b] B[^note_1] C[^c d]\n\n[^c d]: x\n",
            "A\\[^a b\\] B\\[^note_1\\] C[^note_1]\n\n[^note_1]: x\n",
        ),
        // A label gets its suffix first.
        (
            "a[^m n]\n\n[^m n]: A\n\n{{ b }}\n",
            "a[^note_1]\n\nb[^note_2]\n\n[^note_1]: A\n[^note_2]: B\n",
        ),
        (
            "A[^*a|_é_]\n\n[^*a|_é_]: Hi\n",
            "A[^*a|_é_]\n\n[^*a|_é_]: Hi\n",
        ),
        // A later definition of a key is no note.
        ("A[^a]\n\n[^a]: x\n\n[^a]: y\n", "A[^a]\n\n[^a]: x\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(export(Target::Markdown, source), expected, "{source}");
    }
}

#[test]
fn each_character_that_gfm_does_not_read_replaces_the_label() {
    for label in [
        "a\\]b",
        "a&b",
        "a`b",
        "<",
        "a>",
        "\u{202a}",
        "a\u{2069}",
        "a\u{85}",
        "a\u{7f}",
    ] {
        let source = format!("A[^{label}]\n\n[^{label}]: Hi\n");
        let expected = "A[^note_1]\n\n[^note_1]: Hi\n";
        assert_eq!(export(Target::Markdown, &source), expected, "{label:?}");
    }
}

#[test]
fn the_length_of_a_label_counts_code_points() {
    let long = "é".repeat(999);
    let kept = format!("A[^{long}]\n\n[^{long}]: Hi\n");
    assert_eq!(export(Target::Markdown, &kept), kept);
    let source = format!("A[^{long}a]\n\n[^{long}a]: Hi\n");
    let expected = "A[^note_1]\n\n[^note_1]: Hi\n";
    assert_eq!(export(Target::Markdown, &source), expected);
}

/// A generated label makes a link text more likely to read as the label of a note (carve#8889).
#[test]
fn a_link_text_that_reads_as_a_label_keeps_its_destination() {
    let cases = [
        (
            "[\\^note_1](/u) x[^a b]\n\n[^a b]: hi\n",
            "[\\^note_1](/u) x[^note_1]\n\n[^note_1]: hi\n",
        ),
        (
            "[\\^A][r] x[^a]\n\n[^a]: hi\n\n[r]: /u \"t\"\n",
            "[\\^A](/u \"t\") x[^a]\n\n[^a]: hi\n",
        ),
        (
            "= \\^a\n\n</#a> x[^a]\n\n[^a]: hi\n",
            "# ^a\n\n[\\^a](#a) x[^a]\n\n[^a]: hi\n",
        ),
        (
            "[\u{202a}\\^a](/u) x[^a]\n\n[^a]: hi\n",
            "[\\^a](/u) x[^a]\n\n[^a]: hi\n",
        ),
        (
            "[\\^a b](/u) x[^a]\n\n[^a]: hi\n",
            "[^a b](/u) x[^a]\n\n[^a]: hi\n",
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(export(Target::Markdown, source), expected, "{source}");
    }
}

#[test]
fn a_reference_without_a_note_uses_no_replaced_label_under_a_profile() {
    let tree = Carve::new()
        .parse(
            "A[^note_1]\n\n[^a b]: Hi\n",
            &RenderOptions::default().parse_options(),
        )
        .unwrap();
    let mut options = ExportOptions::default();
    options.profile = Profile::Article;
    let written = export::export_to(Target::Markdown, &tree, &options).unwrap();
    assert_eq!(written.output, "A\\[^note_1\\]\n\n[^note_1]: Hi\n");
}

#[test]
fn plain_text_keeps_the_key() {
    let source = "a[^my note]\n\n[^my note]: hello\n";
    let expected = "a[my note]\n\n[^my note]: hello\n";
    assert_eq!(export(Target::Plain, source), expected);
}
