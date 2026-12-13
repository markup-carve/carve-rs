use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn defined_note_calls_in_directive_titles_count_before_body_calls() {
    for (input, expected) in [
        (
            ":::note[Head[^Note]]\nBody[^a\u{a0}%%]\n:::\n\n[^Note]: x\n\n[^a\u{a0}%%]: y\n",
            "::: note \"Head[^Note]\"\nBody[^2]\n:::\n\n[^Note]: x\n\n[^2]: y\n",
        ),
        (
            ":::tip[Head[^A] [^A]]\nBody[^bad\u{a0}%%]\n:::\n\n[^A]: x\n\n[^bad\u{a0}%%]: y\n",
            "::: tip \"Head[^A] [^A]\"\nBody[^2]\n:::\n\n[^A]: x\n\n[^2]: y\n",
        ),
        (
            ":::note[Head[^Missing]]\nBody\n:::\n",
            "::: note \"Head\\[^Missing]\"\nBody\n:::\n",
        ),
        (
            ":::note[Head\\[^A]]\nBody\n:::\n\n[^A]: x\n",
            "\\:::note[Head\\[^A]]\nBody\n\\:::\n\n[^A]: x\n",
        ),
        (
            ":::note[Head\\[^A]]\nBody\n:::\n\n:::tip[Good]\nLater\n:::\n",
            "\\:::note[Head\\[^A]]\nBody\n\\:::\n\n::: tip \"Good\"\nLater\n:::\n",
        ),
        (
            ":::note[Head[^a\\*]]\nBody\n:::\n\n[^a\\*]: x\n",
            "::: note \"Head[^a\\*]\"\nBody\n:::\n\n[^a\\*]: x\n",
        ),
        (
            ":::note[Head[^a b]]\nBody\n:::\n\n[^a b]: x\n",
            "::: note \"Head[\\^a b](x)\"\nBody\n:::\n",
        ),
        (
            ":::note[Head[^a b]]\nBody\n:::\n\n[^a b]: /url \"Tip\"\n",
            "::: note \"Head[\\^a b](/url \\\"Tip\\\")\"\nBody\n:::\n",
        ),
        (
            ":::note[Head\\\\[^A]]\nBody\n:::\n\n[^A]: x\n",
            "::: note \"Head\\\\[^A]\"\nBody\n:::\n\n[^A]: x\n",
        ),
        (
            ":::note[Head\\[^A]]\n```\n:::\n```\nBody\n:::\n\n:::tip[Good]\nLater\n:::",
            "\\:::note[Head\\[^A]]\n\n```\n:::\n```\n\nBody\n\\:::\n\n::: tip \"Good\"\nLater\n:::\n",
        ),
        (
            ":::note[Head\\[^A]]\n:::tip[Inner]\nx\n:::\nBody\n:::\n\n:::tip[Good]\nLater\n:::",
            "\\:::note[Head\\[^A]]\n\n::: tip \"Inner\"\nx\n:::\n\nBody\n\\:::\n\n::: tip \"Good\"\nLater\n:::\n",
        ),
        (
            "<div>\n:::note[Head\\[^A]]\n</div>\n\n:::tip[Good]\nLater\n:::",
            "```=html\n<div>\n:::note[Head\\[^A]]\n</div>\n```\n\n::: tip \"Good\"\nLater\n:::\n",
        ),
        (
            ":::note[Head[^A]]\nBody\n:::\n\n<div>\n[^A]: x\n</div>",
            "::: note \"Head\\[^A]\"\nBody\n:::\n\n```=html\n<div>\n[^A]: x\n</div>\n```\n",
        ),
    ] {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert_eq!(imported.source, expected, "{input:?}");
    }
}

#[test]
fn escaped_brackets_that_balance_keep_the_directive() {
    for (input, expected) in [
        (
            ":::note[Head\\[x\\]]\nB\n:::\n",
            "::: note \"Head[x]\"\nB\n:::\n",
        ),
        (
            ":::note[Head\\[x]]\nB\n:::\n",
            "\\:::note[Head[x]]\nB\n\\:::\n",
        ),
        (":::note[a\\]]\nB\n:::\n", "::: note \"a]\"\nB\n:::\n"),
        (
            ":::note[Head\\[^N\\]]\nB\n:::\n\n[^N]: x\n",
            "::: note \"Head\\[^N]\"\nB\n:::\n\n[^N]: x\n",
        ),
        (
            ":::note[Head\\[x\\] [^N]]\nB\n:::\n\n[^N]: x\n",
            "::: note \"Head[x] [^N]\"\nB\n:::\n\n[^N]: x\n",
        ),
    ] {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert_eq!(imported.source, expected, "{input:?}");
    }
}

#[test]
fn markdown_titles_shield_invalid_openers_and_keep_link_calls() {
    for (input, expected) in [
        (
            ":::note[Head\\[^A]]\nB\n:::\n\n:::tip[Good]\nL\n:::\n",
            "\\:::note[Head\\[^A]]\nB\n\\:::\n\n::: tip \"Good\"\nL\n:::\n",
        ),
        (
            ":::note[Head[^A]]\nB [^A]\n:::\n\n[^A]: /url\n",
            "::: note \"Head[\\^A](/url)\"\nB [\\^A](/url)\n:::\n",
        ),
    ] {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Markdown))
            .unwrap();
        assert_eq!(imported.source, expected, "{input:?}");
    }
}

#[test]
fn an_invalid_title_opens_nothing_and_title_code_keeps_its_calls() {
    for (input, expected) in [
        (
            ":::tip[Out]\n:::note[Bad\\[^A]]\nin\n:::\nafter\n:::\n\n[^A]: x\n",
            "::: tip \"Out\"\n\\:::note[Bad\\[^A]]\nin\n:::\n\nafter\n\\:::\n\n[^A]: x\n",
        ),
        (
            ":::note[Head `[^A]`]\nB\n:::\n\n[^A]: x\n",
            "::: note \"Head \\`\\[^A]`\"\nB\n:::\n\n[^A]: x\n",
        ),
    ] {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert_eq!(imported.source, expected, "{input:?}");
    }
}

#[test]
fn escaped_label_brackets_and_backticks_keep_title_calls() {
    for (input, expected) in [
        (
            ":::note[Head[^a\\]]]\nB[^c]\n:::\n\n[^a\\]]: x\n\n[^c]: y\n",
            "::: note \"Head[^a\\]]\"\nB[^c]\n:::\n\n[^a\\]]: x\n\n[^c]: y\n",
        ),
        (
            ":::note[Head \\`[^A]`]\nB[^b]\n:::\n\n[^A]: x\n\n[^b]: y\n",
            "::: note \"Head \\`[^A]\\`\"\nB[^b]\n:::\n\n[^A]: x\n\n[^b]: y\n",
        ),
    ] {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert_eq!(imported.source, expected, "{input:?}");
    }
}
