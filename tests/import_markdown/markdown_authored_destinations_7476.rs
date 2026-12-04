//! carve#7461, carve#7476, carve#7477: Markdown and GFM import keep authored destinations.
//! Port of `import/test/authored-destinations-7461.test.ts` in carve-js.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

const BOTH: [ImportFormat; 2] = [ImportFormat::Markdown, ImportFormat::Gfm];

fn check(input: &str, expected: &str) {
    for from in BOTH {
        let imported = Carve::new()
            .import_from(
                input,
                from,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .unwrap_or_else(|error| panic!("{input:?}: {error}"));
        assert_eq!(imported.source, expected, "{input:?}");
        let losses: Vec<_> = imported
            .diagnostics
            .iter()
            .map(|diagnostic| format!("{diagnostic:?}"))
            .filter(|text| {
                ["unspellable", "refused", "denied", "dropped"]
                    .iter()
                    .any(|loss| text.contains(loss))
            })
            .collect();
        assert_eq!(losses, Vec::<String>::new(), "{input:?}");
    }
}

#[test]
fn destinations_and_definitions_stay_as_written() {
    let input = "[guide](/größe) and [w](C:\\dir\\a.txt)\n\n[g]\n\n[g]: /größe\n";
    check(input, input);
    check("[a](/x[1].png)\n", "[a](/x[1].png)\n");
    check("[g]\n\n[g]:\n  </größe>\n", "[g]\n\n[g]: /größe\n");
    check("> [g]\n>\n> [g]: /größe\n", "> [g]\n\n[g]: /größe\n");
}

#[test]
fn character_references_become_the_character() {
    check("[guide](/gr&ouml;&szlig;e)\n", "[guide](/größe)\n");
    check("![i](/a&quot;b&#92;c \"t\")\n", "![i](/a\"b\\c \"t\")\n");
    check("[g]\n\n[g]: /gr&ouml;&szlig;e\n", "[g]\n\n[g]: /größe\n");
    check("[f]\n\n[f]: a&NewLine;b\n", "[f]\n\n[f]: a%0Ab\n");
}

#[test]
fn a_character_reference_needs_its_semicolon() {
    let input = "[f]\n\n[f]: /?a=1&copy=2 \"x &copy y\"\n";
    check(input, input);
    check("[f]\n\n[f]: /?a&notit;b\n", "[f]\n\n[f]: /?a&notit;b\n");
}

#[test]
fn an_angle_autolink_carve_cannot_spell_is_a_link() {
    check(
        "<https://api.example.com/users/{id}>\n",
        "[https://api.example.com/users/{id}](https://api.example.com/users/{id})\n",
    );
    check("<a@b>\n", "[a@b](mailto:a@b)\n");
    check("<https://a.b/[x]ü>\n", "<https://a.b/[x]ü>\n");
    check("<a@b.c>\n", "<a@b.c>\n");
    for char in ['{', '}', '|', '^', '`', '\\', '"'] {
        let href = format!("https://a.b/[x]ü{char}c");
        for from in BOTH {
            let source = Carve::new()
                .import_from(
                    &format!("<{href}>\n"),
                    from,
                    &ImportOptions::default(),
                    &LossOptions::default(),
                )
                .unwrap()
                .source;
            let escaped = href.replace('"', "&quot;");
            assert_eq!(
                carve::api::render(source.as_str(), &carve::api::Options::default())
                    .unwrap()
                    .trim_end(),
                format!("<p><a href=\"{escaped}\">{href}</a></p>"),
                "{source:?}"
            );
        }
    }
}

#[test]
fn an_angle_autolink_encodes_a_decoded_space() {
    check(
        "<https://x/a&#32;b>\n",
        "[https://x/a b](https://x/a%20b)\n",
    );
}

#[test]
fn an_escaped_ampersand_starts_no_character_reference() {
    check("[a](/x\\&lt;z)\n", "[a](/x&lt;z)\n");
    check("[a](</x \\&lt;>)\n", "[a](/x%20&lt;)\n");
    check("[f]\n\n[f]: /x\\&lt;z\n", "[f]\n\n[f]: /x&lt;z\n");
}

#[test]
fn a_non_ascii_space_stays_in_a_definition_destination() {
    check("[f]\n\n[f]: /x\u{a0}z\n", "[f]\n\n[f]: /x\u{a0}z\n");
    check("[f]\n\n[f]: /x\u{85}z\n", "[f]\n\n[f]: /x%C2%85z\n");
}

#[test]
fn a_referenced_backslash_stays_before_punctuation() {
    check("[a](/x&#92;&quot;z)\n", "[a](/x\\\"z)\n");
    check("[f]\n\n[f]: /x&#92;&quot;z\n", "[f]\n\n[f]: /x\\\"z\n");
}
