//! carve-rs#5727: a reference key that crosses a line holds that line ending, so the resync behind a mismatch
//! pairs the written breaks with the parse's by the source lines (C2-W-088, as carve-js).

use carve::api::{Carve, FormatOptions};

#[test]
fn a_closer_behind_an_escaped_run_on_a_later_line_stays_bare() {
    let cases = [
        (
            "\\[i]\\[img=a\nb]p.png\\[/img]\n\\[spoiler]\\[b]\\[/tr]\n",
            "\\[i]\\[img=a\nb]p.png\\[/img]\n\\[spoiler]\\[b]\\[\\/tr]\n",
        ),
        (
            "> \\[i]\\[img=a\n> b]p.png\\[/img]\n> \\[spoiler]\\[b]\\[/tr]\n",
            "> \\[i]\\[img=a\n> b]p.png\\[/img]\n> \\[spoiler]\\[b]\\[\\/tr]\n",
        ),
        (
            "1. \\[i]\\[img=a\n   b]p.png\\[/img]\n   \\[spoiler]\\[b]\\[/tr]\n",
            "1. \\[i]\\[img=a\n   b]p.png\\[/img]\n   \\[spoiler]\\[b]\\[\\/tr]\n",
        ),
        (
            "[tr\\]\\[tr]text here\n\\[/b\\]text here\\[tr][url=x\n]\n\\[url=x]text here\n",
            "\\[tr]\\[tr]text here\n\\[\\/b]text here\\[tr]\\[url=x\n]\n\\[url=x]text here\n",
        ),
        (
            "> \\[q\\]\n> \\[q][spoiler]text here[x y\\]b\\[b]a\n> \\[tr]p\\[x y][url=x\n> ]a\n> [/img]p\n",
            "> \\[q]\n> \\[q]\\[spoiler]text here\\[x y]b\\[b]a\n> \\[tr]p\\[x y]\\[url=x\n> ]a\n> \\[\\/img]p\n",
        ),
        (
            "[a][x\ny] \\[i]\\[img=a\nb]p.png\\[/img]\n\\[spoiler]\\[b]\\[/tr]\n\n[x y]: /u\n",
            "[a][x\ny] \\[i]\\[img=a\nb]p.png\\[/img]\n\\[spoiler]\\[b]\\[\\/tr]\n\n[x y]: /u\n",
        ),
        (
            "\\[i]\\[img=a\nb]p.png ![a\nb](u)\n\\[spoiler]\\[b]\\[/tr]\n",
            "\\[i]\\[img=a\nb]p.png ![a\nb](u)\n\\[spoiler]\\[b]\\[\\/tr]\n",
        ),
    ];
    for (source, expected) in cases {
        let result = Carve::new()
            .format_with_diagnostics(source, &FormatOptions::default())
            .unwrap();
        assert!(
            result.diagnostics.is_empty(),
            "{source:?}: {:?}",
            result.diagnostics
        );
        assert_eq!(result.source, expected, "{source:?}");
    }
}
