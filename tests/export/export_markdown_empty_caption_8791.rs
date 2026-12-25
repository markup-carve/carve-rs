use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions, Target};

#[test]
fn a_caption_without_visible_text_writes_nothing() {
    let cases = [
        (
            "> q\n^ {% only a comment %}\n\nx\n\n> > q\n> ^ `y`{=latex}\n>\n> x\n",
            "> q\n\nx\n\n> > q\n>\n> x\n",
        ),
        ("| a |\n^ {% c %}\n\nx\n", "|  |\n| --- |\n| a |\n\nx\n"),
        ("```\na\n```\n^ %% c\n\nx\n", "```\na\n```\n\nx\n"),
        ("![a](b)\n^ {% c %}\n\nx\n", "![a](b)\n\nx\n"),
        ("> q\n^ c {% c %}\n\nx\n", "> q\n\nc\n\nx\n"),
    ];
    for (source, expected) in cases {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        let written =
            export::export_to(Target::Markdown, &tree, &ExportOptions::default()).unwrap();
        assert_eq!(written.output, expected, "{source:?}");
    }
}
