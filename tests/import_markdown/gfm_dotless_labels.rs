//! GFM labels fold lower then upper case, so a dotless i names the label of an i.

use carve::api::{Carve, ImportFormat, ImportOptions};

fn imported(source: &str) -> String {
    Carve::new()
        .import_document(source, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap()
        .source
}

#[test]
fn a_dotless_i_and_an_i_name_the_same_definition() {
    for (input, source) in [
        ("[go][ı]\n\n[i]: /url\n", "[go][i]\n\n[i]: /url\n"),
        ("[go][i]\n\n[ı]: /url\n", "[go][ı]\n\n[ı]: /url\n"),
        (
            "| [ıi] |\n|---|\n\n[iı]: /u\n",
            "|= [ıi][iı] |\n\n[iı]: /u\n",
        ),
        ("[İ]\n\n[i]: /u\n", "[İ]\n\n[i]: /u\n"),
    ] {
        assert_eq!(imported(input), source, "{input:?}");
    }
}

#[test]
fn the_first_definition_wins() {
    assert_eq!(
        imported("[a][ı] [b][i]\n\n[ı]: /1\n[i]: /2\n"),
        "[a][ı] [b][ı]\n\n[ı]: /1\n"
    );
}

#[test]
fn an_abbreviation_expansion_finds_the_definition_too() {
    for (input, source) in [
        (
            "*[ABC]: [go][ı]\n\nABC\n\n[i]: /url\n",
            "*[ABC]: [go][i]\n\nABC\n\n[i]: /url\n",
        ),
        (
            "*[ABC]: [go][i]\n\nABC\n\n[ı]: /url\n",
            "*[ABC]: [go][ı]\n\nABC\n\n[ı]: /url\n",
        ),
    ] {
        assert_eq!(imported(input), source, "{input:?}");
    }
}

#[test]
fn comrak_decides_what_a_definition_is() {
    // Code in an uncalled note is no definition.
    assert_eq!(
        imported("ı\n\n[go][i]\n\n[^n]:\n\n        [i]: /url\n"),
        "ı\n\n\\[go]\\[i]\n\n[^n]: ```\n  [i]: /url\n  ```\n"
    );
    // Two labels that decode to one key stay two definitions.
    assert_eq!(
        imported("[go][ı&amp;]\n\n[i&]: /a\n[i&amp;]: /b\n"),
        "[go](/b)\n\n[i&]: /a\n"
    );
    assert_eq!(
        imported("[i\\|d]: /e\n\n| [x][ı\\\\|d] |\n|---|\n"),
        "|= [x](/e) |\n\n[i|d]: /e\n"
    );
    assert_eq!(imported("[go][ı]\r\r[i]: /url\r"), "[go][i]\n\n[i]: /url\n");
    assert_eq!(
        imported("[a][ı b]\n\n> [i\n> b]: /u\n"),
        "[a][i b]\n\n>\n\n[i b]: /u\n"
    );
}
