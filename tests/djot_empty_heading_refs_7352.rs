//! carve#7352: empty Djot references in headings keep their literal form.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(input: &str) -> (String, Vec<String>) {
    let result = Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    let losses = result
        .diagnostics
        .iter()
        .filter(|entry| entry.channel == "render-loss")
        .map(|entry| entry.code.to_string())
        .collect();
    (result.source, losses)
}

#[test]
fn empty_heading_references_keep_their_source_and_report_the_lost_element() {
    for (input, expected) in [("# [][]", "= [][]\n"), ("# ![][]", "= ![][]\n")] {
        assert_eq!(
            imported(input),
            (
                expected.to_string(),
                vec!["structure-unspellable".to_string()]
            ),
            "{input:?}"
        );
    }
}

#[test]
fn nonempty_heading_references_still_resolve() {
    assert_eq!(
        imported("# A\n\n[A][]"),
        ("= A\n\n[A](#A)\n".into(), vec![])
    );
}

#[test]
fn empty_references_survive_sibling_heading_contexts() {
    let cases = [
        ("## [][]", "== [][]\n"),
        ("> # [][]", "> = [][]\n"),
        ("::: note\n# ![][]\n:::", "{.note}\n:::\n= ![][]\n:::\n"),
        (
            "# before [][] after\n\n- sibling",
            "= before [][] after\n\n- sibling\n",
        ),
        ("# ![x][ ]", "= ![x][ ]\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(imported(input).0, expected, "{input:?}");
    }
}
