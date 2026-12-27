//! djot.js gives a reference with a blank label no destination. The expected results are those of carve-js.

use carve::api::{Carve, ImportFormat, ImportOptions};

fn import(input: &str) -> (String, Vec<String>) {
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap();
    let codes = imported
        .diagnostics
        .iter()
        .map(|entry| entry.code.to_string());
    (imported.source.clone(), codes.collect())
}

#[test]
fn a_blank_label_finds_no_definition() {
    let unspellable = "structure-unspellable";
    for (input, source, codes) in [
        ("[a][ ]\n\n[ ]: /u\n", "a\n", vec![]),
        ("[a][\n]\n\n{.k}\n[ ]: /u\n", "a\n", vec![]),
        ("[a][ ]{.x}\n\n[ ]: /u\n", "[a]{.x}\n", vec![]),
        (
            "![b][ ]\n\n[ ]: /u\n",
            "![b]()\n",
            vec!["image-src-unknown"],
        ),
        ("[a][ ]\n\n[]: /u\n", "[a][ ]\n", vec![unspellable]),
        ("[a][ ]\n", "[a][ ]\n", vec![unspellable]),
    ] {
        let codes: Vec<String> = codes.into_iter().map(str::to_owned).collect();
        assert_eq!(import(input), (source.to_owned(), codes), "{input}");
    }
}

#[test]
fn an_image_with_attributes_keeps_its_element() {
    for (input, source) in [
        ("![b][ ]{.x}\n", "![b](){.x}\n"),
        ("![][]{.x}\n", "![](){.x}\n"),
    ] {
        let codes = vec!["image-src-unknown".to_owned()];
        assert_eq!(import(input), (source.to_owned(), codes), "{input}");
    }
}
