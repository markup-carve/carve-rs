//! carve#7495: spaces and tabs after the destination of a Djot link definition
//! are dropped. Port of carve-js `import/test/djot-definition-spaces-7495.test.ts`.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

const TRAILING: [&str; 7] = ["", " ", "  ", "\t", " \t", "\t ", "         "];

fn source(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{input:?}: {e:?}"))
        .source
}

#[test]
fn one_line() {
    for after in TRAILING {
        for end in ["\n", "\r\n", ""] {
            let input = format!("[x][r]\n\n[r]: /u{after}{end}");
            assert_eq!(source(&input), "[x](/u)\n", "{input:?}");
        }
    }
}

#[test]
fn split_over_lines() {
    for first in TRAILING {
        for last in TRAILING {
            for input in [
                format!("[x][r]\n\n[r]: /u{first}\n  /v{last}\n"),
                format!("[x][r]\n\n[r]:{first}\n  /u{last}\n  /v{first}\n"),
                format!("[x][r]\r\n\r\n[r]: /u{first}\r\n  /v{last}\r\n"),
            ] {
                assert_eq!(source(&input), "[x](/u/v)\n", "{input:?}");
            }
        }
    }
}

#[test]
fn in_a_container() {
    assert!(source("[x][r]\n\n> [r]: /u \n>  /v \n").contains("[x](/u/v)"));
    assert!(source("[x][r]\n\n- [r]: /u \n").contains("[x](/u)"));
    assert!(source("[x][r]\n\n::: box\n[r]: /u \n:::\n").contains("[x](/u)"));
}

#[test]
fn ends_before_the_next_block() {
    assert_eq!(
        source("[x][r] [y][s]\n\n[r]: /u \n[s]: /w\t\n\npara\n"),
        "[x](/u) [y](/w)\n\npara\n"
    );
    assert_eq!(source("[x][r]\n\n[r]: /u \npara\n"), "[x](/u)\n\npara\n");
}

#[test]
fn a_title_or_second_word_stays_text() {
    for after in TRAILING {
        assert_eq!(
            source(&format!("[r]: /u \"t\"{after}\n")),
            source("[r]: /u \"t\"\n")
        );
        assert_eq!(source(&format!("[r]: /u v{after}\n")), "[r]: /u v\n");
    }
}

#[test]
fn a_footnote_definition_stays_a_footnote() {
    assert_eq!(source("a[^n]\n\n[^n]: /u \n"), "a[^n]\n\n[^n]: /u\n");
}
