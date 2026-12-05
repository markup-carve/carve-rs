//! carve#7513: C2-W-088 and C2-W-146 hold for the text of captions and titles as for that of paragraphs.

use carve::api::{Carve, FormatOptions};

const TEXTS: [&str; 8] = [
    r"\`a b\` c\`",
    r"\:s\: and u\:",
    r"\@joe and a\@b \@",
    r"\{\=a=} and \{=",
    r"\[a](u) and \[c",
    r"\*a* b \*c",
    r"\{%a%} and \{%",
    r"\`a b\` `c`",
];

const OWNERS: [(&str, &str); 7] = [
    ("![x](i)\n^ ", "\n"),
    ("| c |\n^ ", "\n"),
    ("```\nx\n```\n^ ", "\n"),
    ("> q\n^ ", "\n"),
    ("::: figure\n![x](i)\n:::\n^ ", "\n"),
    ("- ![x](i)\n  ^ ", "\n"),
    ("::: warning \"", "\"\nx\n:::\n"),
];

fn format(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap()
}

#[test]
fn captions_and_titles_escape_every_opener_of_a_reported_kind() {
    for text in TEXTS {
        let paragraph = format!("{text}\n");
        assert_eq!(format(&paragraph), paragraph);
        for (before, after) in OWNERS {
            let source = format!("{before}{text}{after}");
            assert_eq!(format(&source), source);
        }
    }
}

#[test]
fn a_title_escapes_a_pair_that_lint_reports() {
    assert_eq!(
        format("::: warning \"a ~~c~~ b\"\nx\n:::\n"),
        "::: warning \"a \\~\\~c~~ b\"\nx\n:::\n"
    );
}

#[test]
fn the_kinds_of_a_caption_and_of_its_block_stay_apart() {
    let source = "| `c |\n^ \\`a b\\`\n\n> \\`a b\\`\n^ c`\n";
    assert_eq!(format(source), source);
}
