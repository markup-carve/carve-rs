//! C2-W-003, C2-W-075, C2-W-079, C2-W-088: parity with carve-js#5998.
use carve::api::{Carve, EncodeOptions, FormatOptions, Options, encode_tree_with};

fn tree_without_source_length(carve: &Carve, source: &str) -> serde_json::Value {
    let tree = carve.parse(source, &Options::default()).unwrap();
    let json = encode_tree_with(&tree, {
        let mut value = EncodeOptions::default();
        value.positions = false;
        value
    });
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value.as_object_mut().unwrap().remove("srcByteLength");
    value
}

fn fmt(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap()
}

#[test]
fn terminal_hard_break_reads_back_without_a_loss() {
    for (source, expected) in [
        ("\\[^[\\`[`[[^]\\[]][]\\", "\\[^[\\`[`[[^]\\[]][]\\"),
        ("\\[^[\\`[`[[^]\\^]][]\\[\\", "\\[^[\\`[`[[^]\\^]][][\\"),
        ("a\n\\[^[\\`[`[[^]\\[]][]\\", "a\n\\[^[\\`[`[[^]\\[]][]\\"),
        ("> \\[^[\\`[`[[^]\\[]][]\\", "> \\[^[\\`[`[[^]\\[]][]\\"),
        ("- \\[^[\\`[`[[^]\\[]][]\\", "- \\[^[\\`[`[[^]\\[]][]\\"),
    ] {
        let input = format!("{source}\n");
        assert_eq!(fmt(&input), format!("{expected}\n"), "{source:?}");
    }
}

#[test]
fn only_a_key_loss_can_settle_through_the_verbatim_reference() {
    assert_eq!(
        fmt("\\[^[\\`[`[[^]`^[]][]][\n"),
        "\\[^[\\`[`[[^]`^[]][]][\n"
    );

    for (source, written) in [
        ("\\[^[\\`[`[[^]\\[]][a]\\[", "\\[^\\[\\`[`\\[\\[^\\][]][a]["),
        ("\\[^[\\`[`[[^]\\[]][[]\\[", "\\[^\\[\\`[`\\[\\[^\\][]][[]["),
        ("\\[^[\\`[`[[^]\\[][[]\\[", "\\[^\\[\\`[`[[^]\\[][[]["),
    ] {
        let input = format!("{source}\n");
        let expected = format!("{written}\n");
        let first = fmt(&input);
        assert_eq!(first, expected, "{source:?}");
        assert_eq!(fmt(&first), first, "{source:?}");
        let carve = Carve::new();
        assert_eq!(
            tree_without_source_length(&carve, &first),
            tree_without_source_length(&carve, &input),
            "{source:?}"
        );
    }
}
