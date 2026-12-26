//! The caption of a claimed list table under the profiles that refuse a block extension.

use carve::api::{Carve, ParseOptions, Tree, extensions};
use carve::export::{self, ExportOptions};
use carve::options::{Profile, RenderOptions};

fn table(caption: &str) -> String {
    format!("::: list-table{caption}\n- - [a][ref]\n  - b\n:::\n")
}

fn exports(tree: &Tree, options: &ExportOptions) -> [String; 3] {
    [
        export::to_plain_text(tree, options).unwrap().output,
        export::to_markdown(tree, options).unwrap().output,
        export::to_ansi(tree, options).unwrap().output,
    ]
}

#[test]
fn the_degraded_form_is_that_of_the_div() {
    let nested = table(" \"C [c][ref]\"").replace('\n', "\n  ");
    let cases = [
        (table(" \"C\" [Set]"), "C - - a - b"),
        (table(" \"C [c][ref]\" [Set]"), "C c - - a - b"),
        (table(" \"C ![alt][ref]\""), "C [img: alt] - - a - b"),
        (table(" \"C[^n]\""), "C - - a - b"),
        (
            format!("{}\n= H\n", table(" \"C </#H>\"")),
            "C H - - a - b\n\n# H",
        ),
        (table(" \"C [x][no]\""), "C x - - a - b"),
        (table(""), "- - a - b"),
        (format!("- x\n\n  {nested}\n"), "- x\n\n  C c - - a - b"),
        (
            format!(":::: note \"N\"\n{}::::\n", table(" \"C [c][ref]\"")),
            "N C c - - a - b",
        ),
    ];
    let core = Carve::new();
    let mut claiming = Carve::new();
    claiming
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .unwrap();
    for (block, plain) in cases {
        let source = format!("{block}\n[ref]: /r\n\n[^n]: note\n");
        let claimed = claiming.parse(&source, &ParseOptions::default()).unwrap();
        let unclaimed = core.parse(&source, &ParseOptions::default()).unwrap();
        for profile in [Profile::Comment, Profile::Minimal] {
            let mut options = ExportOptions::default();
            options.profile = profile;
            let written = exports(&claimed, &options);
            assert_eq!(written[0], format!("{plain}\n"));
            assert_eq!(written, exports(&unclaimed, &options), "{source}");

            let mut options = RenderOptions::default();
            options.profile = profile;
            let html = core.render(&source, &options).unwrap();
            assert_eq!(claiming.render(&source, &options).unwrap(), html);
            assert_eq!(claiming.render_tree(&claimed, &options).unwrap(), html);
            assert_eq!(core.render_tree(&claimed, &options).unwrap(), html);
        }
    }
}
