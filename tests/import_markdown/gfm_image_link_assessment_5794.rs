use carve::api::{Carve, ImportFormat, ImportOptions};

fn import(input: &str) -> carve::api::Imported {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("import")
}

fn fidelity(result: &carve::api::Imported, code: &str) -> Vec<String> {
    result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == code)
        .map(|entry| {
            entry
                .assessment
                .as_ref()
                .expect("assessment")
                .fidelity
                .as_str()
                .to_owned()
        })
        .collect()
}

#[test]
fn a_link_lost_inside_an_image_is_assessed() {
    let cases = [
        ("![foo [bar](/url)](/url2)", "![foo bar](/url2)\n"),
        ("![[[foo](uri1)](uri2)](uri3)", "![[foo](uri2)](uri3)\n"),
    ];
    for (input, source) in cases {
        let result = import(input);
        assert_eq!(result.source, source);
        assert_eq!(fidelity(&result, "markdown-paragraph"), ["degraded"]);
        assert_eq!(fidelity(&result, "markdown-image"), ["preserved"]);
        assert_eq!(fidelity(&result, "markdown-link"), ["degraded"]);
    }
    let prefixes = ["", "x ", "> ", "- ", "> > ", "- > "];
    let descriptions = [
        "[bar](/url)",
        "pre [bar](/url)",
        "[bar](/url) post",
        "pre [bar](/url) post",
    ];
    let suffixes = ["", " tail"];
    for i in 0..1000 {
        let input = format!(
            "{}![{}](/img{}){}",
            prefixes[i % prefixes.len()],
            descriptions[(i / 6) % descriptions.len()],
            i,
            suffixes[(i / 24) % suffixes.len()]
        );
        let result = import(&input);
        assert_eq!(
            fidelity(&result, "markdown-paragraph"),
            ["degraded"],
            "{input:?}"
        );
        assert_eq!(
            fidelity(&result, "markdown-image"),
            ["preserved"],
            "{input:?}"
        );
        assert_eq!(
            fidelity(&result, "markdown-link"),
            ["degraded"],
            "{input:?}"
        );
    }
}

#[test]
fn a_lost_image_link_does_not_degrade_a_preserved_sibling() {
    let result = import("![foo [bar](/u)](/img) [good](/other)");
    assert_eq!(
        fidelity(&result, "markdown-link"),
        ["degraded", "preserved"]
    );
    let denied = import("![foo [bar](/u)](/img) [good](/u) [bad](javascript:x)");
    assert_eq!(
        fidelity(&denied, "markdown-link"),
        ["degraded", "degraded", "degraded"]
    );
}

#[test]
fn a_lost_angle_autolink_keeps_its_source_kind() {
    let result = import("![<https://a.test>](/img)");
    assert_eq!(fidelity(&result, "markdown-autolink"), ["degraded"]);
    assert!(fidelity(&result, "markdown-link").is_empty());
}

#[test]
fn a_lost_image_link_in_an_uncalled_note_is_assessed() {
    let result = import("[^n]: ![foo [bar](/u)](/img)");
    assert_eq!(fidelity(&result, "markdown-link"), ["degraded"]);
}

#[test]
fn a_lost_image_link_in_a_repeated_note_is_assessed() {
    let result = import("[^n]: first\n[^n]: ![foo [bar](/u)](/img)\n\n[^n]");
    assert!(fidelity(&result, "markdown-link").contains(&"degraded".to_owned()));
}
