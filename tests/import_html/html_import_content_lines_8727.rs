//! C2-W-088, C2-W-092 (carve#8727): each line of a missing node that would end it takes a backslash, also behind another
//! one.
use carve::api::{self, Carve, FormatOptions, ImportOptions};

#[test]
fn each_line_that_ends_the_node_takes_its_backslash() {
    for (html, source) in [
        (
            "<h2><span class=k>a\n```\n::: d</span></h2>",
            "== [a\n   \\```\n   \\::: d]{.k}\n",
        ),
        (
            "<ul><li><h3><span class=k>a\n1. r\n1. r</span></h3></li></ul>",
            "- === [a\n      1\\. r\n      1\\. r]{.k}\n",
        ),
        (
            "<h2><span class=k>a\n# h\n| x |\n1. r\n| x |</span></h2>",
            "== [a\n   # h\n   \\| x |\n   1. r\n   \\| x |]{.k}\n",
        ),
        (
            "<dl><dt><span class=k>a\n```\n::: d</span></dt><dd>d</dd></dl>",
            ":: [a\n   \\```\n   \\::: d]{.k}\n: d\n",
        ),
        (
            "<h2><span class=k>x <b>a\n```\n%% c</b></span></h2>",
            "== [x *a\n   \\```\n   \\%% c*]{.k}\n",
        ),
    ] {
        let imported = api::import_document(html, &ImportOptions::default()).unwrap();
        assert_eq!(imported.source, source);
        let codes = imported.diagnostics.iter().map(|d| format!("{:?}", d.code));
        let losses: Vec<_> = codes.filter(|c| c.contains("Unspellable")).collect();
        assert!(losses.is_empty(), "{losses:?}");
        let formatted = Carve::new().format(source, &FormatOptions::default());
        assert_eq!(formatted.unwrap(), source);
    }
}

/// The closer behind the last line keeps it from opening a block, and a fenced container ends the column of an item.
#[test]
fn a_line_that_opens_nothing_stays_bare() {
    for source in [
        "== [a\n   \\| x |\n   ***]{.k}\n",
        "== [a\n   \\::: |\n   \\***\n   ***]{.k}\n",
        "- ::: note\n  == [a\n     1. r\n     \\| x |\n     b]{.k}\n  :::\n",
    ] {
        let formatted = Carve::new().format(source, &FormatOptions::default());
        assert_eq!(formatted.unwrap(), source);
    }
}

/// What stands behind the node on its last line counts as well.
#[test]
fn the_whole_written_line_decides() {
    for (html, source) in [
        (
            "<h2><span class=k>a\n| x |</span> |</h2>",
            "== [a\n   \\| x |]{.k} |\n",
        ),
        (
            "<h2><b><span class=k>a\n| x |</span></b> |</h2>",
            "== *[a\n   \\| x |]{.k}* |\n",
        ),
        (
            "<h2><span class=k>a\n```\n| x |</span> |</h2>",
            "== [a\n   \\```\n   \\| x |]{.k} |\n",
        ),
        (
            "<h2><span class=k>a\n| x |\n***<br>b</span></h2>",
            "== [a\n   \\| x |\n   ***\\\n   b]{.k}\n",
        ),
    ] {
        let imported = api::import_document(html, &ImportOptions::default()).unwrap();
        assert_eq!(imported.source, source);
    }
}
