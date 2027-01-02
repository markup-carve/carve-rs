//! carve-rs#6544: an include path that reads as a snippet name keeps its quotes.
use carve::api::{Carve, FormatOptions};

#[test]
fn a_path_stays_an_include() {
    for (source, expected) in [
        ("{{ \"$intro\" }}\n", "{{ \"$intro\" }}\n"),
        ("{{ \"$1-a_b\" }}\n", "{{ \"$1-a_b\" }}\n"),
        ("> - {{ \"$intro\" }}\n", "> - {{ \"$intro\" }}\n"),
        // None of these is a snippet use.
        ("{{ \"$intro\" @code }}\n", "{{ $intro @code }}\n"),
        ("{{ \"$intro\" #part }}\n", "{{ $intro #part }}\n"),
        ("{{ \"$intro.crv\" }}\n", "{{ $intro.crv }}\n"),
        ("{{ $intro }}\n", "{{ $intro }}\n"),
    ] {
        for input in [source, expected] {
            let formatted = Carve::new().format(input, &FormatOptions::default());
            assert_eq!(formatted.unwrap(), expected);
        }
    }
}
