//! C2-I-074 with C2-I-089 and C2-I-118: images over several lines form behind any number of notes that
//! never close, also past the depth limit (carve#8723, carve#8743). The counts are those of the rule
//! read word for word.

const TEXT_NOTE: &str = "![a %% ]\nx %% [^\n![b %% [[]](u)\n^[[^`]]`\n";
const OPEN_NOTE: &str = "^[![a %% ]\nx %% [^\n![b %% [[]](u)\n";
const OPEN_IMAGES: &str = "![^[ %% ]\n![[^x][[ %% ]](u)]\n";
const OPEN_DELIMITERS: &str = "![^[ %% ]\n![[^x][[ %% ]](u)]*x\n";
const MANY_PASSES: &str =
    "![^[ *}/[[]\n![[^x][[ %% ]](u)]*x\n![^[ %% ]\n![[^x][[ %% ]](u)]\n/ ](u)\n";

fn render(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

fn images(source: &str) -> usize {
    render(source).matches("<img").count()
}

#[test]
fn each_image_up_to_the_depth_limit() {
    for count in [1, 15, 35, 60, 100, 198] {
        assert_eq!(
            images(&TEXT_NOTE.repeat(count)),
            count,
            "{count} text notes"
        );
        assert_eq!(
            images(&OPEN_NOTE.repeat(count)),
            count,
            "{count} open notes"
        );
    }
    assert_eq!(images(&MANY_PASSES.repeat(28)), 28);
}

#[test]
fn images_past_the_depth_limit() {
    for (group, counts, formed) in [
        (TEXT_NOTE, [209, 210, 250, 800], 199),
        (OPEN_NOTE, [208, 209, 250, 800], 198),
        (OPEN_IMAGES, [221, 250, 300, 800], 197),
    ] {
        for count in counts {
            assert_eq!(images(&group.repeat(count)), formed, "{count} of {group:?}");
        }
    }
}

#[test]
fn images_past_the_depth_limit_with_long_lines_between() {
    for words in [140, 1000] {
        let line = format!("{}x\n", "word ".repeat(words));
        assert_eq!(
            images(&format!("{TEXT_NOTE}{line}").repeat(250)),
            199,
            "{words} words"
        );
        assert_eq!(
            images(&format!("{OPEN_NOTE}{line}").repeat(250)),
            198,
            "{words} words"
        );
    }
}

#[test]
fn images_behind_an_open_image_and_an_open_delimiter() {
    for (count, formed) in [(90, 91), (135, 136), (160, 161), (180, 181), (250, 200)] {
        let source = format!("{}![a %% b](v)\n", OPEN_DELIMITERS.repeat(count));
        assert_eq!(images(&source), formed, "{count}");
    }
}

#[test]
fn one_group() {
    let html = "<p>^[<img src=\"u\" alt=\"a %% ]\nx %% [^\n![b %% [[]\"></p>";
    assert_eq!(render(OPEN_NOTE), html);
}

/// The bound on the reads leaves the images in front of what uses them up.
mod bounds {
    use super::images;

    fn long() -> String {
        format!(
            "{}^[x ^[a]\n![q %% ]\n{}]]\n",
            "x ".repeat(1050),
            "x %% ]\n".repeat(30)
        )
    }

    fn in_spans(count: usize) -> String {
        "x %%\n` %%`\n".repeat(count)
    }

    const LAST: &str = " %%\n^[[^]\n[![^[[^[][[``]] %%[[\n``] %%]()";

    #[test]
    fn a_percent_sign_waits_for_its_turn_behind_code_spans() {
        for spans in [0, 4, 10, 12, 14] {
            let source = format!("{}![^[{}{LAST}", long(), in_spans(spans));
            assert_eq!(images(&source), 1, "{spans}");
        }
    }

    #[test]
    fn a_percent_sign_waits_for_its_turn_behind_comments_that_took_reads() {
        let source = format!(
            "{}![^[{}{}{LAST}",
            long(),
            "a".repeat(2200),
            "x %% ]\n".repeat(4)
        );
        assert_eq!(images(&source), 1);
    }

    #[test]
    fn images_in_front_of_many_percent_signs_in_code_spans() {
        let source = format!(
            "{}^[![{}{}]",
            super::OPEN_NOTE.repeat(35),
            in_spans(10),
            "a".repeat(2200)
        );
        assert_eq!(images(&source), 35);
    }

    #[test]
    fn an_image_in_front_of_runs_that_end_early() {
        let front = long().replace("]]\n", "x ![a %% [\ny %% ](u)\n]]\n");
        let source = format!(
            "{front}![^[{}{}{} %%\n^[]",
            "a".repeat(2200),
            "x %% ]\n".repeat(4),
            in_spans(4)
        );
        assert_eq!(images(&source), 1);
    }

    #[test]
    fn any_number_of_notes_that_are_text() {
        let source = format!("{}^[{}\n![x %% ]\nx\nx", long(), "^[[^[]]".repeat(20_000));
        assert_eq!(images(&source), 0);
    }
}
