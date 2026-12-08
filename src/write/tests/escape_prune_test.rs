use super::*;

/// The characters the read-back parses of one `format` of `unit` repeated `n` times read.
fn read_chars(unit: &str, written: &str, n: usize) -> usize {
    let source = unit.repeat(n);
    let tree = parse_plain(&source).unwrap_or_default();
    let before = READ_CHARS.with(std::cell::Cell::get);
    let (output, losses) = format_tree(&tree, Some(&source), &Settings::default());
    assert_eq!(output, written.repeat(n));
    assert_eq!(losses.len(), 0);
    READ_CHARS.with(std::cell::Cell::get) - before
}

fn assert_linear(unit: &str, written: &str) {
    let (small, large) = (
        read_chars(unit, written, 16),
        read_chars(unit, written, 128),
    );
    assert!(
        large <= small * 12,
        "16 units read {small} characters, 128 units {large}"
    );
}

#[test]
fn list_items_with_kept_escapes_read_linearly() {
    assert_linear("* * * {\\{#i}\n* * * # h\n", "* * * {\\{#i}\n* * * = h\n");
}

#[test]
fn paragraph_lines_with_kept_escapes_read_linearly() {
    assert_linear("w {\\{#i}\n", "w {\\{#i}\n");
}
