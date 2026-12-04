//! carve-rs#5209: pending block attributes reach a reference definition as in djot.js.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn definition_attributes_follow_djot_scoping() {
    let cases = [
        // carve#7402: a group in a quote stays in it.
        (
            "> {.a}\n\n> {.b}\n\n[r]: /u\n\n[x][r]\n",
            ">\n\n>\n\n[x](/u)\n",
        ),
        ("> {.b}\n\n[r]: /u\n\n[x][r]\n", ">\n\n[x](/u)\n"),
        ("{.b}\n\n[r]: /u\n\n[x][r]\n", "[x](/u)\n"),
        ("{.b}\n[r]: /u\n\n[x][r]\n", "[x](/u){.b}\n"),
        ("{.t}\n> [a]: /x\n\n[l][a]\n", "{.t}\n>\n\n[l](/x)\n"),
        (
            "{.target}\n[r]: /u\n{.own}\n[s]: /v\n\n[x][r] [y][s]\n",
            "[x](/u){.target} [y](/v){.own}\n",
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(source(input), expected, "{input:?}");
    }
}

#[test]
fn later_class_pair_replaces_stacked_classes() {
    let cases = [
        (
            "{.a}\n{class=b .c}\n[r]: /u\n\n[x][r]\n",
            "[x](/u){.b .c}\n",
        ),
        ("{.a}\n{class=b .c}\npara\n", "{.b .c}\npara\n"),
        ("{class=b}\n{.a}\npara\n", "{.b .a}\npara\n"),
        ("{.a}\n{#i}\npara\n", "{#i .a}\npara\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(source(input), expected, "{input:?}");
    }
}
