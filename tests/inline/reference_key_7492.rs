//! C2-H-185: a `data-carve-ref` whose key no label can hold is ignored (carve#7492).

use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions, Options};

const IGNORED: &str = "import-carrier-ignored";

fn import(html: &str) -> (String, Vec<String>) {
    let result = api::import_document(html, &ImportOptions::default()).expect("import");
    (
        result.source,
        result
            .diagnostics
            .into_iter()
            .map(|d| d.code.to_string())
            .collect(),
    )
}

fn link(key: &str) -> String {
    format!("<a href=\"/o\" data-carve-ref=\"{key}\">t</a>")
}

fn check(html: &str, source: &str, codes: &[&str]) {
    let (found, found_codes) = import(html);
    assert_eq!(found, source, "{html}");
    assert_eq!(found_codes, codes, "{html}");
}

#[test]
fn a_key_without_a_label_imports_inline() {
    for key in ["a %% b", "a]b", "a[b", "a\\\\[b", "[x]"] {
        check(&format!("<p>{}</p>", link(key)), "[t](/o)\n", &[IGNORED]);
        let image = format!("<p><img src=\"/o\" alt=\"t\" data-carve-ref=\"{key}\"></p>");
        check(&image, "![t](/o)\n", &[IGNORED]);
    }
    for key in ["a%%b", "a\\[b\\]", "@x", "a|b"] {
        let (source, codes) = import(&format!("<p>{}</p>", link(key)));
        assert!(codes.is_empty(), "{key}");
        assert!(source.contains(&format!("[{key}]: /o")), "{source}");
    }
}

#[test]
fn a_bracket_stays_in_a_key_that_finds_a_heading() {
    let html = |href: &str| {
        format!("<h1 id=\"a-b\">a[b</h1><p><a href=\"{href}\" data-carve-ref=\"a[b\">t</a></p>")
    };
    check(&html("#a-b"), "{#a-b}\n= a[b\n\n[t][a[b]\n", &[]);
    check(&html("#z"), "{#a-b}\n= a[b\n\n[t](#z)\n", &[IGNORED]);
}

#[test]
fn the_text_of_a_collapsed_reference_spells_its_key() {
    let html = |attributes: &str, text: &str| {
        format!(
            "<h1 id=\"A-b\">A [b]</h1><p>x <a {attributes} data-carve-ref=\"A [b]\" data-carve-ref-collapsed>{text}</a></p>"
        )
    };
    let heading = "{#A-b}\n= A [b]\n\nx ";
    for attributes in ["href=\"#A-b\"", ""] {
        check(
            &html(attributes, "A [b]"),
            &format!("{heading}[A [b]][]\n"),
            &[],
        );
    }
    check(
        &html("href=\"/o\"", "y"),
        &format!("{heading}[y](/o)\n"),
        &[IGNORED],
    );
    check(&html("", "y"), &format!("{heading}y\n"), &[IGNORED]);
    // carve#7515: an empty text spells no key.
    check(
        "<p><a data-carve-ref=\"a]b\" data-carve-ref-collapsed></a>x</p>",
        "x\n",
        &[IGNORED],
    );
}

#[test]
fn an_escaped_pipe_has_no_label_in_a_cell() {
    let link = link("a\\|b");
    check(
        &format!("<table><tr><td>{link}</td></tr></table>"),
        "| [t](/o) |\n",
        &[IGNORED],
    );
    check(
        &format!("<p>{link}</p>"),
        "[t][a\\|b]\n\n[a\\|b]: /o\n",
        &[],
    );
}

#[test]
fn an_element_without_a_destination_is_its_content() {
    let first = "<a href=\"/o\" data-carve-ref=\"a[b\">x</a>";
    let two = [IGNORED, IGNORED];
    check(
        &format!("<p>{first} <a data-carve-ref=\"a[b\">y</a> z</p>"),
        "[x](/o) y z\n",
        &two,
    );
    check(
        &format!("<p>{first} <a title=\"T\" data-carve-ref=\"a[b\">y</a></p>"),
        "[x](/o) [y]{title=T}\n",
        &two,
    );
    let nested = format!(
        "<p>{first} <a data-carve-ref=\"a[b\"><b>y <img src=\"javascript:x\" alt=\"q\" data-carve-ref=\"a[b\"></b></a></p>"
    );
    assert_eq!(import(&nested).0, "[x](/o) *y q*\n");
    let image = "<img src=\"javascript:x\" alt=\"q\" title=\"T\" longdesc=\"/d\"";
    assert_eq!(
        import(&format!("<p>{first} {image} data-carve-ref=\"a[b\"></p>")).0,
        import(&format!("<p><a href=\"/o\">x</a> {image}></p>")).0
    );
}

#[test]
fn a_denied_image_alone_in_its_block_is_its_alt_text() {
    let codes = ["import-destination-denied", IGNORED];
    let image =
        "<img src=\"javascript:x\" alt=\"q\" data-carve-ref=\"a]b\" data-carve-ref-collapsed>";
    check(&format!("<p>{image}</p>"), "q\n", &codes);
    check(
        &format!("<figure>{image}<figcaption>c</figcaption></figure>"),
        "::: figure\nq\n:::\n^ c\n",
        &codes,
    );
}

#[test]
fn alt_text_with_a_comment_spells_the_key() {
    for (form, label) in [("collapsed", "[]"), ("shortcut", "")] {
        let image = |alt: &str| {
            format!(
                "<p>x <img src=\"/o\" alt=\"{alt}\" data-carve-ref=\"a %% b\" data-carve-ref-{form}></p>"
            )
        };
        let kept = format!("x ![a %% b]{label}\n\n[a %% b]: /o\n");
        check(&image("a %% b"), &kept, &[]);
        check(&image("t"), "x ![t](/o)\n", &[IGNORED]);
    }
}

#[test]
fn each_element_keeps_its_title_attributes_and_destination() {
    check(
        "<p><a href=\"/o\" title=\"T\" class=\"c\" data-carve-ref=\"a[b\" data-carve-ref-collapsed>t</a> <a href=\"/p\" data-carve-ref=\"a[b\" data-carve-ref-shortcut>u</a></p>",
        "[t](/o \"T\"){.c} [u](/p)\n",
        &[IGNORED, IGNORED],
    );
    for key in ["a[b", "a]b"] {
        check(
            &format!(
                "<div class=\"line-block\" data-carve-line-block><p>x <a href=\"/o\" data-carve-ref=\"{key}\">t<br>u</a></p></div>"
            ),
            "::: |\nx [t](/o)\n[u](/o)\n:::\n",
            &[IGNORED],
        );
    }
}

#[test]
fn every_key_keeps_its_link() {
    let atoms = ["a", " ", "[", "]", "\\", "%%", "|", "@", "`", "*"];
    let carve = Carve::new();
    for key in atoms
        .iter()
        .flat_map(|a| atoms.map(|b| format!("k{a}{b}k")))
    {
        if key.contains("  ") {
            continue;
        }
        let link = link(&key);
        for html in [
            format!("<p>{link}</p>"),
            format!("<table><tr><td>{link}</td></tr></table>"),
            format!(
                "<figure><img src=\"/i\" alt=\"i\" data-carve-ref=\"{key}i\"><figcaption>{link}</figcaption></figure>"
            ),
        ] {
            let (source, codes) = import(&html);
            assert!(codes.iter().all(|code| code == IGNORED), "{html} {codes:?}");
            let rendered = carve.render(&source, &Options::default()).expect("render");
            assert_eq!(
                rendered.matches("<a href=\"/o\">t</a>").count(),
                1,
                "{html}"
            );
        }
    }
}

#[test]
fn an_unresolved_djot_reference_without_a_label_stays_text() {
    // C2-W-088 keeps the first Stage B candidate that reads back. A second
    // bracket escape from the earlier iterative writer is no longer placed.
    for (input, source) in [
        ("[t][a %% b]", "\\[t][a \\%% b]\n"),
        ("![t][a %% b]", "!\\[t][a \\%% b]\n"),
        ("[a %% b][] x", "\\[a \\%% b][] x\n"),
        ("![a %% b][] x", "![a %% b][] x\n"),
        ("[t][a\u{a0}%% b]", "\\[t][a\u{a0}\\%% b]\n"),
        // The alt text of the image around it is its plain text.
        ("![[q][a %% b]][y]\n\n[y]: /u", "![q](/u)\n"),
        (
            "[[q][a %% b]][y]\n\n[y]: /u",
            "[\\[q\\][a \\%% b]][y]\n\n[y]: /u\n",
        ),
    ] {
        let found = Carve::new()
            .import_from(
                input,
                ImportFormat::Djot,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .expect("Djot import")
            .source;
        assert_eq!(found, source, "{input}");
    }
}
