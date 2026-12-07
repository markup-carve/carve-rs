//! carve#7055 (carve#2848): a Djot word attribute takes the 0.1.17 word. Port of carve-js
//! `djot-word-attributes.ts` (carve-js#5882, #5957, #5966, #5967); the expected sources are carve-js main.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, WriteOptions};

fn import(source: &str) -> String {
    let carve = Carve::new();
    let imported = carve
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("the import succeeds");
    carve
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .expect("the imported tree writes")
        .output
}

#[test]
fn a_word_attribute_takes_the_0_1_17_word() {
    let cases = [
        ("\\{a\\_b}{.c}", "[{a_b}]{.c}\n"),
        ("x\\{a\\_b}{.c}", "[x{a_b}]{.c}\n"),
        ("x \\{a\\_b}{.c} y", "x [{a_b}]{.c} y\n"),
        ("> \\{a\\_b}{.c}", "> [{a_b}]{.c}\n"),
        ("a\\*\u{2003}b{.x}", "a*\u{2003}[b]{.x}\n"),
        ("[t]\\]{.c}", "\\[t][\\]]{.c}\n"),
        ("[t]\\}{.c}", "\\[t][}]{.c}\n"),
        ("x|y\\_{.c}", "x|[y_]{.c}\n"),
        ("}a\\*{.c}", "}[a*]{.c}\n"),
        ("a{1\\]{.c}", "a\\{[1\\]]{.c}\n"),
        ("a\\_b{.c} _[t]\\]{.d}_", "[a_b]{.c} /\\[t][\\]]{.d}/\n"),
        ("x\n\\[t\\]\\]{.c}", "x\n[[t]\\]]{.c}\n"),
        ("\\[t\\]\\]{.c}", "[[t]\\]]{.c}\n"),
        ("w\\[^x\\]{.c}", "[w\\[^x\\]]{.c}\n"),
        ("{t}\\]{.c}", "[{t}\\]]{.c}\n"),
        ("x{a\\_b}\\]{.c}", "[x{a_b}\\]]{.c}\n"),
        ("{a\\_b}z{.c}", "[{a_b}z]{.c}\n"),
        ("\\{t}\\]{.c}", "[{t}\\]]{.c}\n"),
        ("{ t}\\]{.c}", "\\{ [t}\\]]{.c}\n"),
        ("_}\\_{.c}", "[\\_}_]{.c}\n"),
        ("a\\*}\\]{.c}", "[a*}\\]]{.c}\n"),
        ("{-}\\]{.c}", "\\{-[}\\]]{.c}\n"),
        ("[x *a]b\\_{.c}*](u)", "[x *[a\\]b_]{.c}*](u)\n"),
        ("[link x]y\\*{.c}](u)", "[link [x\\]y*]{.c}](u)\n"),
        ("[t]z{.c}", "\\[t][z]{.c}\n"),
        ("x|yz{.c}", "x|[yz]{.c}\n"),
        ("<x>z{.c}", "<x>[z]{.c}\n"),
        ("x>z{.c}", "x>[z]{.c}\n"),
        ("}az{.c}", "}[az]{.c}\n"),
        ("x]yz{.c}", "x][yz]{.c}\n"),
        ("x[yz{.c}", "x[[yz]{.c}\n"),
        ("a[t]z{.c}", "a\\[t][z]{.c}\n"),
        ("_a[t]1{#i}_", "/a\\[t][1]{#i}/\n"),
        ("{a}z{.c}", "[{a}z]{.c}\n"),
        ("x}{.c}", "[x}]{.c}\n"),
        ("b\n|z{.c}", "b\n[|z]{.c}\n"),
        ("[link x]y{.c}](u)", "[link [x\\]y]{.c}](u)\n"),
        ("*s*z{.c}", "*s*[z]{.c}\n"),
        ("_e_z{.c}", "/e/[z]{.c}\n"),
        ("*s*\\]{.c}", "*s*[\\]]{.c}\n"),
        ("^s^z{.c}", "{^s^}[z]{.c}\n"),
        ("x*s*z{.c}", "x{*s*}[z]{.c}\n"),
        ("a *a*b*c*z{.c}", "a {*a*}b{*c*}[z]{.c}\n"),
        ("*s\\]*z{.c}", "*s]*[z]{.c}\n"),
        ("[x_e_yz{.c}](u)", "[x{/e/}[yz]{.c}](u)\n"),
        ("*a b*z{.c}", "*a b*[z]{.c}\n"),
        ("*[t]*z{.c}", "*[t]*[z]{.c}\n"),
        ("{*s*}z{.c}", "*s*[z]{.c}\n"),
        ("*s* z{.c}", "*s* [z]{.c}\n"),
        ("a\u{2003}{.d}", "a\u{2003}\n"),
        ("+#>{-}]{.c}", "+#>[\\{-}\\]]{.c}\n"),
        ("a{-b{.c}", "a{-[b]{.c}\n"),
        ("t[^n]\n\n[^n]: |z{.c}", "t[^n]\n\n[^n]: [|z]{.c}\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(import(source), expected, "{source:?}");
    }
}

#[test]
fn a_large_escaped_paragraph_keeps_its_word() {
    let source = format!("{}\\{{a\\_b}}{{.c}}", "\\*".repeat(130_000));
    assert!(import(&source).contains("{a_b}]{.c}"));
}
