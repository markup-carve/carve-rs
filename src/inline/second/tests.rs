//! Images behind notes that stay open (carve 8723 and 8743): the second reading against the rule word
//! for word, which takes a whole read per comment.
use crate::inline::passes::modes::{Mode, take_read, take_settled, with_cap, with_mode};

const TEXT_NOTE: &str = "![a %% ]\nx %% [^\n![b %% [[]](u)\n^[[^`]]`\n";
const OPEN_NOTE: &str = "^[![a %% ]\nx %% [^\n![b %% [[]](u)\n";
const OPEN_DELIMITERS: &str = "![^[ %% ]\n![[^x][[ %% ]](u)]*x\n";
const OPEN_IMAGES: &str = "![^[ %% ]\n![[^x][[ %% ]](u)]\n";
/// Behind it the first reading takes a guess.
fn long() -> String {
    format!("{}^[x ^[a]\n![q %% ]\n{}]]\n", "x ".repeat(1050), "x %% ]\n".repeat(30))
}

fn render(source: &str) -> String {
    crate::render(source, &crate::RenderOptions::default())
}

fn literally(source: &str) -> String {
    with_mode(Mode::Literal, || render(source))
}

/// Checks the second reading on its own, also where the first one takes no guess.
fn check_second(source: &str) {
    let second = with_mode(Mode::Second, || render(source));
    assert_eq!(second, literally(source), "{source:?}");
}

fn check(source: &str) {
    assert_eq!(render(source), literally(source), "{source:?}");
}

/// How often the second reading reads each byte, or 0 without one.
fn reads_per_byte(source: &str) -> usize {
    take_read();
    render(source);
    take_read() / source.len()
}

/// The same with a note that stays open and an image that does.
fn long_image() -> String {
    format!("^[^[]![{}]]\n", "x %% ]\n".repeat(200))
}

mod walk {
    use super::*;

    #[test]
    fn an_image_that_starts_with_the_note() {
        check(&(long_image() + "![^[[^[] %%[\n] %%]](u)\nx"));
    }

    #[test]
    fn a_comment_that_bares_a_note_behind_the_part() {
        check(&(long_image() + "![[ %%^[^[](`)\nx %%]\n^[^[](`)]](u)`"));
    }

    #[test]
    fn an_empty_pair_that_is_no_tail_of_an_empty_label() {
        check(&(long_image() + "![^[[ %%[\n][](`)` %%]]()`"));
    }

    #[test]
    fn a_first_pass_between_that_bares_the_note() {
        check(&(long_image() + "![[ %%^[^[](`)\n^[^[](`)]][ %%](`)\nx %%]\n^[^[](`)]]()`"));
    }

    /// The second reading takes other passes here than the rule does, and would lose the image.
    #[test]
    fn no_image_of_the_first_reading_is_lost() {
        for rest in [
            "![ %%\n^[^[](`)]^[![[ %%^[^[](`)[[](`)]]]^[[^[]^[^[](`)]]()`",
            "^[^[](`)]^[^[](`)`![[ %%^[^[](`)\n[[x](`)]]][ %%](`)\n]^[[^[]^[^[](`)]]()`",
        ] {
            check(&(long_image() + rest));
        }
    }

    #[test]
    fn a_rest_that_closes_brackets_behind_the_part() {
        check_second("![[ %%]`\nx %%]\n` %%[\n]]]()");
        check_second("![[![ %%`\nx %%]\n[` %%]\n]()");
    }

    #[test]
    fn a_rest_that_was_told_of_below_other_brackets() {
        check(&("![![ %%]`\n".to_owned() + &"x %%*\n".repeat(200) + "`\nx\n" + &OPEN_NOTE.repeat(50)));
    }

    #[test]
    fn a_tail_by_a_bracket_on_the_line_in_front() {
        check(&(OPEN_IMAGES.repeat(50) + "^[^[x\n](https://a.com)"));
    }

    #[test]
    fn groups_past_a_low_cap() {
        for group in [TEXT_NOTE, OPEN_NOTE, OPEN_DELIMITERS, OPEN_IMAGES] {
            for count in [1, 5, 8, 11, 12, 13, 14, 16, 25] {
                with_cap(12, || check_second(&group.repeat(count)));
            }
        }
    }

    #[test]
    fn a_first_pass_that_goes_on_with_closed_brackets() {
        with_cap(12, || check_second(
            "^[^[x](`) ]\n^[^[k]x](`) ] ![ %% ]\n]]\n^[^[x](`^[![a %% ]\nx %% [^\n![b %% [[]](u)\nx ^[[^`]]`^[`[^![[]^[[^] %%][^]](u)\n\
             ^[a ![b{*% %% ]% b](v)\n^[a ![b %% ]\n[^x(u)\n[]\n![ %%\n*} [k]]][ %%\ny []\n",
        ));
    }

    #[test]
    fn a_hidden_note_around_one_that_the_first_pass_opens() {
        with_cap(12, || check_second("[[[[[[^[[^`]]`^[![[`] %%]\n![^[*[^x][[ %%]]]]()"));
    }

    #[test]
    fn a_comment_that_bares_many_code_spans() {
        with_cap(12, || check_second("![[[[\n^[[^`]]` %%[\n![[[[*/[]]`](`[][)]][ %%]]()]]"));
    }

    #[test]
    fn a_closer_that_depends_on_the_depth_of_the_first_pass() {
        with_cap(12, || check_second("![^[[[^[[ %%\n%%]]]]*!*x[[^`]*x\n*[[*[[`]*]*x]*x\n^[[][^][]"));
    }

    #[test]
    fn counts_what_was_settled_far_behind_a_part_for_it() {
        let reads = reads_per_byte(&TEXT_NOTE.repeat(401));
        assert!((1..100).contains(&reads), "{reads}");
    }

    #[test]
    fn reads_twice_as_many_groups_about_as_often() {
        for group in [TEXT_NOTE, OPEN_NOTE, OPEN_IMAGES] {
            let (one, two) = (reads_per_byte(&group.repeat(400)), reads_per_byte(&group.repeat(800)));
            assert!(one > 0 && 10 * two < 14 * one, "{group:?}: {one} and {two}");
        }
    }
}

mod open_notes {
    use super::*;

    fn openers(count: usize) -> String {
        "x ![ %% ]\ny ]\n".repeat(count)
    }

    #[test]
    fn groups() {
        check(&TEXT_NOTE.repeat(35));
        check(&OPEN_NOTE.repeat(35));
        check(&format!("{}]\n", OPEN_NOTE.repeat(15)));
        check(&format!("{}](u)\n{}", OPEN_NOTE.repeat(21), OPEN_DELIMITERS.repeat(9)));
        check(&format!("{}x ![a %% [\ny %% ](u)\n", format!("{TEXT_NOTE}\\\n").repeat(20)));
        check(&format!("{}[^x]][[^x]a][", "^[[![a %% ]]\nx %% [^\n![b %% []](u)\n".repeat(28)));
        check(&format!("{}{}]\n", "^[^[x](`) ] ![ %% ]\n".repeat(40), TEXT_NOTE.repeat(3)));
    }

    #[test]
    fn open_delimiters() {
        let tail = "![a %% b](v)\n";
        for group in [OPEN_DELIMITERS, "![^[  %% ]%% ]\n![[^x][[ %% ]](u)]*x\n\\\n", OPEN_IMAGES] {
            check(&format!("{}{tail}", group.repeat(38)));
        }
    }

    #[test]
    fn behind_many_comments() {
        for (count, source) in [
            (40, "^[^[x](`) ] ![ %% ]\n![b %% ]\nx z`\nx\n](v)\n"),
            (40, "^[![[^] %%]\n[^![[ %%]](u)\n"),
            (40, "x ^[[^`]]`^[`[^![[]^[[^] %%][^]](u)"),
            (40, "x ![^[ %% ]\ny %% [[\nz %% ]](u)"),
            (90, "^[[^][![^[ %%\n[[^]]][[ %%]]]()"),
            (90, "^[^[](`)]*[*`[*)\n[[^`^[![ %%]\n[[]]()"),
            (90, "^[[^`]]`[^`]`]]![ %%[\n`]]"),
            (90, "^[![^[[^`] %%]]]`\n![[[ %%]]()]]"),
            (90, "^[^[](`)]^[^[[[[[^`]]`[`]]]^[[^`]]`[^`]]`]]"),
        ] {
            check(&format!("{}{source}", openers(count)));
        }
    }

    #[test]
    fn takes_back_what_parts_settled_behind_a_percent_sign_that_they_did_not_meet() {
        check_second("![^[[^[][[``]] %%[[\n``] %%]()");
    }

    #[test]
    fn reads_the_groups_a_bounded_number_of_times() {
        for group in [TEXT_NOTE, OPEN_NOTE, OPEN_DELIMITERS] {
            let (few, many) = (reads_per_byte(&group.repeat(190)), reads_per_byte(&group.repeat(1600)));
            assert!(few < 90 && many < 200, "{group:?}: {few} and {many}");
        }
    }
}

/// What one part recorded counts for a later read only while that read would show the same.
#[test]
fn comments_that_change_what_was_recorded() {
    let front = long();
    for source in [
        "^[![[ %%[]\n%%]][`^[[ %%\n] %%]()",
        "^[![[ %%`\n%%]][`^[[ %%\n] %%]()",
        "^[[^![ %%]\n%%[^]()\n%%[][\n%%[^]",
        "^[![[^![ %%]\n%%[^]()\n%%[][\n%%[^]",
        "^[[^[^![ %%]\n%%[^]()\n%%[][\n%%[^]",
        "^[^[^[](`)]![^[`]\n]`^[[^[``] %%``] %%]`]",
        "^[^[^[](`)]![^[`]\n]`^[[^``] %%``] %%]`]",
        "^[^[](`)[[^[`]\n]`^[[^[``] %%``] %%]`]",
        "^^[^[](`)]![^]\n^[[^[``] %%``] %%]`]",
        "^[[^]\n[![^[[^[][[``] %%`[[\n[]] %%[`[\n``] %%]()[[\n]]",
        "![^[ %%\n^[[^]\n[![^[[^[][[``]] %%[[\n``] %%]()",
        "![^[ %%%%[^] ]\n^[![]\n][[![^[[^[][[``]] %%[[\n``%%[^]] ![%%]()[[\n]]",
    ] {
        check(&format!("{front}{source}"));
        // Without an image opener nothing keeps a `%%`, and the rule word for word does not apply.
        if source.contains("![") {
            check_second(source);
        }
    }
}

mod skipped_pass {
    use super::*;

    const TAIL: &str = "[![^[[^[][[``]] %%[[\n``] %%]()[[\n]]";

    #[test]
    fn short_sources() {
        for source in [
            format!("^[[^]\n{TAIL}"),
            format!("^[]\n{TAIL}"),
            format!("![^[ %% ]\n^[[^]\n{TAIL}"),
            "![^[[^](u)] %% [``]] %%[[[\n^[]``] %%]()\n![^[[^[][[``]] %%[[\n``] %%]()".into(),
            "![^[][^`] %%]]]`\n![[ %%]]()]]".into(),
            "![^[\n[][]] %%][[^``] %%]()".into(),
        ] {
            check_second(&source);
        }
    }

    #[test]
    fn behind_a_long_text() {
        let front = long();
        for source in [
            "![^[[^[][`^[[``]] %%[[\n``] %%]()".into(),
            "![^[[^[][![^[[``]] %%[[\n``] %%]()".into(),
            format!("![^[ %% ]\n %%^[[^]\n]{}", &TAIL[1..]),
            format!("![^[ %% ]\n^[![]\n]{TAIL}"),
            "^[^[](`)]![^[[^[][[``]] %%[``] %%]([^]\n^[![^[[^`] %%]]]`\n![[[ %%]]()]]".into(),
            "^[[^`]]`![^[[^[][\n``]] %%[[[``] %%] %%]](()\n^[![^[[^`] %%]]]`\n![[[ %%]]()]]".into(),
        ] {
            check_second(&source);
            check(&format!("{front}{source}"));
        }
        for words in [1, 1050] {
            let source = format!(
                "{}^[x ^[a]\n![q %% ]\n{}]]\n^[[^]\n{TAIL}",
                "x ".repeat(words),
                "x %% ]\n".repeat(30)
            );
            assert_eq!(render(&source).matches("<img").count(), 1, "{words}");
            check(&source);
        }
    }

    #[test]
    fn a_family() {
        let fronts = ["", "^[[^]\n", "^[]\n", "[^]\n", "![^[ %% ]\n^[[^]\n", "![^[[^[][[``]] %%[[\n``] %%]()\n"];
        let inners = ["[^[][[``]]", "^[``]^[[``]]", "[^[][][]]", "[^[][[``\n]]", "[^[][[``] %%[[\n]]"];
        for front in fronts {
            for inner in inners {
                for close in ["``] %%]()", "``][\n``] %%]()", "``]\n %%]()", "]] %%]()"] {
                    for end in ["[[\n]]", "[[()\n]]", "\n"] {
                        check_second(&format!("{front}[![^[{inner} %%[[\n{close}{end}"));
                    }
                }
            }
        }
    }
}

/// Contents of random parts under a low depth cap, each against the rule.
#[test]
fn generated_contents() {
    const PARTS: [&str; 24] = [
        "![", "![", "[", "]", "]", "^[", "^[", "[^", " %%", " %%", "\n", "\n", "`", "``", "](u)", "]()", "*", "x ",
        "{*", "*}", "](`)", ":n[", "{% c %}", OPEN_NOTE,
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state >> 33).unwrap_or_default() % below
    };
    let mut checked = 0;
    take_settled();
    for _ in 0..6000 {
        let source: String = (0..=next(40)).filter_map(|_| PARTS.get(next(PARTS.len()))).copied().collect();
        if source.contains("![") && source.contains("%%") && !source.contains("\n\n") {
            with_cap(8, || check_second(source.trim()));
            checked += 1;
        }
    }
    assert!(checked > 2000 && take_settled() > 1000, "{checked}");
}
