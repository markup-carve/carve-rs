use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn gfm(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn reconstructs_reported_list_item() {
    let input = "- Item.\n\n  <!-- carve: ::: note -->\n  Body.\n\n  <!-- carve: ::: -->\n";
    let source = "- Item.\n\n  ::: note\n  Body.\n  :::\n";
    assert_eq!(gfm(input), source);
    assert_eq!(
        carve::render(source, &carve::Options::default()),
        "<ul>\n  <li>Item.\n    <aside class=\"admonition note\" aria-label=\"Note\">\n      <p>Body.</p>\n    </aside>\n  </li>\n</ul>"
    );
}

#[test]
fn retains_fields_and_siblings() {
    assert_eq!(
        gfm(
            "- Item.\n\n   <!-- carve: ::: tip \"Head\" -->\n   Body.\n   <!-- carve: ::: -->\n\n- Next.\n"
        ),
        "- Item.\n\n  ::: tip \"Head\"\n  Body.\n  :::\n\n- Next.\n"
    );
    assert_eq!(
        gfm("<!-- carve: ::: warning [Label] -->\nBody.\n<!-- carve: ::: -->\n"),
        "::: warning [Label]\nBody.\n:::\n"
    );
    assert_eq!(
        gfm(
            "<!-- carve: ::: note -->\nOne.\n<!-- carve: ::: -->\n\n<!-- carve: ::: tip -->\nTwo.\n<!-- carve: ::: -->\n"
        ),
        "::: note\nOne.\n:::\n\n::: tip\nTwo.\n:::\n"
    );
}

#[test]
fn restores_title_label_and_attribute_carriers() {
    assert_eq!(
        gfm("<!-- carve: ::: tip \"Head\" -->\n**Head**\n\nBody.\n\n<!-- carve: ::: -->\n"),
        "::: tip \"Head\"\nBody.\n:::\n"
    );
    assert_eq!(
        gfm(
            "<!-- carve: ::: tip \"Head\" [Label] -->\n**Head**\n**Label**\nBody.\n<!-- carve: ::: -->\n"
        ),
        "::: tip \"Head\" [Label]\nBody.\n:::\n"
    );
    assert_eq!(
        gfm(
            "<!-- carve: {#foo .custom} -->\n<!-- carve: ::: tip -->\nBody.\n<!-- carve: ::: -->\n"
        ),
        "{#foo .custom}\n::: tip\nBody.\n:::\n"
    );
}

#[test]
fn nests_and_leaves_invalid_carriers() {
    let nested = "<!-- carve: :::: note -->\nOuter.\n\n<!-- carve: ::::: tip -->\nInner.\n<!-- carve: ::::: -->\n\nAfter.\n<!-- carve: :::: -->\n";
    assert_eq!(
        gfm(nested),
        ":::: note\nOuter.\n\n::: tip\nInner.\n:::\n\nAfter.\n::::\n"
    );
    assert_eq!(
        gfm("<!-- carve: ::: note -->\nBody.\n"),
        "%% carve: ::: note\n\nBody.\n"
    );
    assert_eq!(gfm("<!--ordinary-->\n"), "%% ordinary\n");
    assert_eq!(
        gfm("A <!-- carve: ::: note --> B <!-- carve: ::: --> C\n"),
        "A `<!-- carve: ::: note -->`{=html} B `<!-- carve: ::: -->`{=html} C\n"
    );
}

#[test]
fn restores_reference_titles_and_escaped_comment_punctuation() {
    assert_eq!(
        gfm("<!-- carve: ::: note \"see [x][r]\" -->\nBody.\n<!-- carve: ::: -->\n\n[r]: /u\n"),
        "::: note \"see [x][r]\"\nBody.\n:::\n\n[r]: /u\n"
    );
    assert_eq!(
        gfm("<!-- carve: ::: note \"a --\\> b\" -->\nBody.\n<!-- carve: ::: -->\n"),
        "::: note \"a --> b\"\nBody.\n:::\n"
    );
}
