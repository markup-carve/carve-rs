//! A `BBCode` quote reads its attribution from `name` and `author` fields (carve#3341).
use std::process::Command;

fn import(name: &str, input: &str) -> (String, String) {
    let dir =
        std::env::temp_dir().join(format!("carve-bbcode-quote-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("q.bb"), input).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["import", "--from", "bbcode", "q.bb"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(0), "{input}");
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn bbcode_quote_name_and_author_fields_are_the_caption() {
    for input in [
        "[quote name=\"bob\"]x[/quote]",
        "[quote name=bob]x[/quote]",
        "[quote author=\"bob\"]x[/quote]",
    ] {
        let (carve, diagnostics) = import("caption", input);
        assert_eq!(carve, "> x\n^ bob\n", "{input}");
        assert_eq!(diagnostics, "", "{input}");
    }
}

#[test]
fn bbcode_quote_field_without_a_caption_place_is_reported() {
    let (carve, diagnostics) = import("dropped", "[quote name=\"bob\" post=5]x[/quote]");
    assert_eq!(carve, "> x\n^ bob\n");
    assert_eq!(
        diagnostics,
        "q.bb:1:1: warning import-attribute-dropped Dropped unsupported quote field post\n"
    );
}
