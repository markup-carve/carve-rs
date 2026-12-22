//! C2-W-125, C2-W-088: a strong whose text reads as an abbreviation definition takes one backslash in that text. The
//! repair gives no kind and no braced form, and the lines behind it are read as in the bare parse.
use carve::api::{Carve, FormatOptions, ParseOptions, WriteOptions};

#[test]
fn strong_that_reads_as_a_definition_takes_one_backslash() {
    let carve = Carve::new();
    for (source, expected) in [
        ("*[e]\\: `c`*\n", "*\\[e]: `c`*\n"),
        ("*[e]\\: a\nb*\n", "*\\[e]: a\nb*\n"),
        ("{*[e]\\: `c`*}\n", "*\\[e]: `c`*\n"),
        ("*[e]\\: x*\n[i]\n", "*\\[e]: x*\n[i]\n"),
        ("*[e]\\: x*\n[i]: b\n", "*\\[e]: x*\n\\[i]: b\n"),
        ("*[e]\\: x*\n*[f]\\: y*\n", "*\\[e]: x*\n*\\[f]: y*\n"),
        ("*[e]\\: x*\n- b\n", "*\\[e]: x*\n\\- b\n"),
        ("*[e]\\: x*\n[^i]: b\n", "*\\[e]: x*\n[^i]\\: b\n"),
    ] {
        let written = carve.format(source, &FormatOptions::default()).unwrap();
        assert_eq!(written, expected, "fmt {source:?}");
        let again = carve.format(expected, &FormatOptions::default()).unwrap();
        assert_eq!(again, expected, "stable {expected:?}");
    }
}

#[test]
fn definition_repair_keeps_the_other_repairs_of_its_line() {
    let carve = Carve::new();
    for (source, expected) in [
        (
            "*\\[a]: \\--* ^[\\][^[b]\\]][]\n",
            "*\\[a]: -\\-* ^[\\][^[b]\\]][]\n",
        ),
        ("*\\[e]: \\[z\\]* {\\/z/}\n", "*\\[e]: [z]* \\{\\/z/}\n"),
    ] {
        let tree = carve.parse(source, &ParseOptions::default()).unwrap();
        let written = carve
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .unwrap();
        assert_eq!(written.source, expected, "write {source:?}");
        assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
    }
}
