//! C2-W-125, C2-W-088: a strong whose text reads as an abbreviation definition takes one backslash in that text. The
//! repair gives no kind and no braced form, and the lines behind it are read as in the bare parse.
use carve::api::{Carve, FormatOptions};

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
