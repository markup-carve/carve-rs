//! C2-W-097, CC-2979: continued image alt lines keep list markers as text.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options, WriteOptions};

#[test]
fn html_image_alt_list_markers_remain_text_inside_containers() {
    let carve = Carve::default();
    for (marker, escaped) in [
        ("- b", "\\- b"),
        ("* b", "\\* b"),
        (". b", "\\. b"),
        ("1. b", "1\\. b"),
        ("a. b", "a\\. b"),
        ("I.  b", "I\\.  b"),
        ("3) b", "3\\) b"),
    ] {
        for (open, close, prefix) in [
            ("<ul><li>x ", " y</li></ul>", "- x "),
            ("<dl><dt>T</dt><dd>x ", " y</dd></dl>", ":: T\n: x "),
        ] {
            let input = format!("{open}<img src=\"/o\" alt=\"a\n{marker}\">{close}");
            let imported = carve
                .import_from(
                    &input,
                    ImportFormat::Html,
                    &ImportOptions::default(),
                    &LossOptions::default(),
                )
                .unwrap();
            assert_eq!(
                imported.source,
                format!("{prefix}![a\n  {escaped}](/o) y\n"),
                "{input}"
            );
            assert!(
                imported
                    .diagnostics
                    .iter()
                    .all(|d| d.channel == "import-assessment"),
                "{input}: {:?}",
                imported.diagnostics
            );
        }
    }
}

#[test]
fn a_reference_image_keeps_its_folded_alt_key() {
    let carve = Carve::default();
    for input in [
        "![a\n- b][]\n\n[a - b]: /o\n",
        "![a\n1. b]\n\n[a 1. b]: /o\n",
    ] {
        let tree = carve.parse(input, &Options::default()).unwrap();
        assert_eq!(carve.write(&tree, &WriteOptions::default()).unwrap(), input);
    }
}
