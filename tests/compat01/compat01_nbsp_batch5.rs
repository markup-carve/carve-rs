//! Complete plain, Markdown, ANSI and Carve writer pins for no-break spaces.
use carve::api::{self, Carve, FormatOptions, ParseOptions};
use carve::export::{self, ExportOptions};

// Tagged 0.1.14 no-break-space input 0: complete writer outputs.
#[test]
fn compat01_nbsp_0() {
    let source = "x[^f]\n\n[^f]: \u{a0}note\n";
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    let opts = ExportOptions::default();
    assert_eq!(
        export::to_plain_text(&tree, &opts).expect("plain").output,
        "x[f]\n\n[^f]: \u{a0}note\n"
    );
    assert_eq!(
        export::to_markdown(&tree, &opts).expect("markdown").output,
        "x[^f]\n\n[^f]: \u{a0}note\n"
    );
    assert_eq!(
        export::to_ansi(&tree, &opts).expect("ansi").output,
        "x\u{1b}[36m\u{1b}[1m[f]\u{1b}[0m\n\n\u{1b}[36m\u{1b}[2m[^f]\u{1b}[0m \u{a0}note\n"
    );
    assert_eq!(
        Carve::new()
            .format(source, &FormatOptions::default())
            .expect("fmt"),
        "x[^f]\n\n[^f]: \u{a0}note\n"
    );
}

// Tagged 0.1.14 no-break-space input 1: complete writer outputs.
#[test]
fn compat01_nbsp_1() {
    let source = "| a | b |\n| \u{a0}c\u{a0} | d |\n";
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    let opts = ExportOptions::default();
    assert_eq!(
        export::to_plain_text(&tree, &opts).expect("plain").output,
        "a | b\n\u{a0}c\u{a0} | d\n"
    );
    assert_eq!(
        export::to_markdown(&tree, &opts).expect("markdown").output,
        "|  |  |\n| --- | --- |\n| a | b |\n| \u{a0}c\u{a0} | d |\n"
    );
    assert_eq!(
        export::to_ansi(&tree, &opts).expect("ansi").output,
        "\u{1b}[2m┌─────┬───┐\u{1b}[0m\n\u{1b}[2m│\u{1b}[0m a   \u{1b}[2m│\u{1b}[0m b \u{1b}[2m│\u{1b}[0m\n\u{1b}[2m│\u{1b}[0m \u{a0}c\u{a0} \u{1b}[2m│\u{1b}[0m d \u{1b}[2m│\u{1b}[0m\n\u{1b}[2m└─────┴───┘\u{1b}[0m\n"
    );
    assert_eq!(
        Carve::new()
            .format(source, &FormatOptions::default())
            .expect("fmt"),
        "| a | b |\n| \u{a0}c\u{a0} | d |\n"
    );
}

// Tagged 0.1.14 no-break-space input 2: complete writer outputs.
#[test]
fn compat01_nbsp_2() {
    let source = "![alt](i.png)\n^ \u{a0}caption\u{a0}\n";
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    let opts = ExportOptions::default();
    assert_eq!(
        export::to_plain_text(&tree, &opts).expect("plain").output,
        "alt\n\u{a0}caption\u{a0}\n"
    );
    assert_eq!(
        export::to_markdown(&tree, &opts).expect("markdown").output,
        "![alt](i.png)\n\u{a0}caption\u{a0}\n"
    );
    assert_eq!(
        export::to_ansi(&tree, &opts).expect("ansi").output,
        "\u{1b}[35m[img:\u{1b}[0m alt\u{1b}[35m]\u{1b}[0m\n\u{1b}[3m\u{1b}[2m\u{a0}caption\u{a0}\u{1b}[0m\n"
    );
    assert_eq!(
        Carve::new()
            .format(source, &FormatOptions::default())
            .expect("fmt"),
        "![alt](i.png)\n^ \u{a0}caption\u{a0}\n"
    );
}

// Tagged 0.1.14 no-break-space input 3: complete writer outputs.
#[test]
fn compat01_nbsp_3() {
    let source = "x[^f]\n\n[^f]:   note\n";
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    let opts = ExportOptions::default();
    assert_eq!(
        export::to_plain_text(&tree, &opts).expect("plain").output,
        "x[f]\n\n[^f]: note\n"
    );
}

// Tagged 0.1.14 no-break-space input 4: complete writer outputs.
#[test]
fn compat01_nbsp_4() {
    let source = "x[^f]\n\n[^f]: a\u{a0}b\n";
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    let opts = ExportOptions::default();
    assert_eq!(
        export::to_plain_text(&tree, &opts).expect("plain").output,
        "x[f]\n\n[^f]: a\u{a0}b\n"
    );
    assert_eq!(
        export::to_markdown(&tree, &opts).expect("markdown").output,
        "x[^f]\n\n[^f]: a\u{a0}b\n"
    );
    assert_eq!(
        export::to_ansi(&tree, &opts).expect("ansi").output,
        "x\u{1b}[36m\u{1b}[1m[f]\u{1b}[0m\n\n\u{1b}[36m\u{1b}[2m[^f]\u{1b}[0m a\u{a0}b\n"
    );
    assert_eq!(
        Carve::new()
            .format(source, &FormatOptions::default())
            .expect("fmt"),
        "x[^f]\n\n[^f]: a\u{a0}b\n"
    );
}
