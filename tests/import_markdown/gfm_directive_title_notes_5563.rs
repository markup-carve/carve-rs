use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn defined_note_calls_in_directive_titles_count_before_body_calls() {
    for (input, expected) in [
        (
            ":::note[Head[^Note]]\nBody[^a\u{a0}%%]\n:::\n\n[^Note]: x\n\n[^a\u{a0}%%]: y\n",
            "::: note \"Head[^Note]\"\nBody[^2]\n:::\n\n[^Note]: x\n\n[^2]: y\n",
        ),
        (
            ":::tip[Head[^A] [^A]]\nBody[^bad\u{a0}%%]\n:::\n\n[^A]: x\n\n[^bad\u{a0}%%]: y\n",
            "::: tip \"Head[^A] [^A]\"\nBody[^2]\n:::\n\n[^A]: x\n\n[^2]: y\n",
        ),
        (
            ":::note[Head[^Missing]]\nBody\n:::\n",
            "::: note \"Head\\[^Missing]\"\nBody\n:::\n",
        ),
        (
            ":::note[Head\\[^A]]\nBody\n:::\n\n[^A]: x\n",
            "\\:::note[Head\\[^A]]\nBody\n\\:::\n\n[^A]: x\n",
        ),
        (
            ":::note[Head\\[^A]]\nBody\n:::\n\n:::tip[Good]\nLater\n:::\n",
            "\\:::note[Head\\[^A]]\nBody\n\\:::\n\n::: tip \"Good\"\nLater\n:::\n",
        ),
        (
            ":::note[Head[^a\\*]]\nBody\n:::\n\n[^a\\*]: x\n",
            "::: note \"Head[^a\\*]\"\nBody\n:::\n\n[^a\\*]: x\n",
        ),
        (
            ":::note[Head[^a b]]\nBody\n:::\n\n[^a b]: x\n",
            "::: note \"Head[\\^a b](x)\"\nBody\n:::\n",
        ),
    ] {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert_eq!(imported.source, expected, "{input:?}");
    }
}
