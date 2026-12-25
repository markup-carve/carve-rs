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
