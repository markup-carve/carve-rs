//! carve#7172: GFM import keeps a footnote label as its first definition writes
//! it. Expected values are carve-js 142f131a (`gfm-note-label-case-7172.test.ts`).

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

const CASES: &[(&str, &str)] = &[
    (
        "Text[^Note].\n\n[^Note]: Body.\n",
        "Text[^Note].\n\n[^Note]: Body.\n",
    ),
    (
        "Text[^NOTE] and [^note].\n\n[^Note]: Body.\n",
        "Text[^Note] and [^Note].\n\n[^Note]: Body.\n",
    ),
    (
        "Text[^Ärger] [^ärger].\n\n[^ÄRGER]: Body.\n",
        "Text[^ÄRGER] [^ÄRGER].\n\n[^ÄRGER]: Body.\n",
    ),
    (
        "Text[^ẞ] [^ss].\n\n[^ß]: Body.\n",
        "Text[^ß] [^ß].\n\n[^ß]: Body.\n",
    ),
    (
        "Text[^MiXeD-Ab].\n\n[^mixed-ab]: Body.\n",
        "Text[^mixed-ab].\n\n[^mixed-ab]: Body.\n",
    ),
    (
        "- a[^X]\n\n> b[^x]\n\n[^X]: Body[^Y].\n\n[^Y]: Two.\n",
        "- a[^X]\n\n> b[^X]\n\n[^X]: Body[^Y].\n\n[^Y]: Two.\n",
    ),
    (
        "A[^Note].\n\n[^Note]: First.\n\n[^NOTE]: Second.\n",
        "A[^Note].\n\n[^Note]: First.\n",
    ),
    ("Only.\n\n[^Unused]: Body.\n", "Only.\n\n[^Unused]: Body.\n"),
    (
        "| h |\n|---|\n| x[^Ä] |\n\n[^Ä]: Body.\n",
        "|= h |\n| x[^Ä] |\n\n[^Ä]: Body.\n",
    ),
];

#[test]
fn gfm_note_labels_keep_the_definition_spelling() {
    for &(input, expected) in CASES {
        let imported = Carve::new()
            .import_from(
                input,
                ImportFormat::Gfm,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .expect("GFM import");
        assert_eq!(imported.source, expected, "{input:?}");
    }
}
