//! C2-I-077 (carve-rs#6486): most comments are settled by the first read of the content, so a long
//! paragraph of open brackets needs no second read for each.
use carve::lint::{LintOptions, lint};

fn starts(source: &str) -> Vec<u32> {
    lint(source, &LintOptions::default())
        .iter()
        .filter(|finding| finding.code == "comment-in-reference-label")
        .map(|finding| finding.pos.expect("position").start_offset)
        .collect()
}

#[test]
fn the_bracket_of_an_image_opens_no_footnote_label() {
    assert_eq!(starts("![^[ %% ]"), [0; 0]);
    assert_eq!(starts(&"![^[ %% ]\n".repeat(400)), [0; 0]);
    // The backslash takes the `!`, so `[^` opens the label.
    assert_eq!(starts(r"\![^a %% b]"), [5]);
    assert_eq!(starts(r"\\![^a %% b]"), [0; 0]);
}

#[test]
fn a_label_among_open_brackets_is_reported_on_every_line() {
    for line in ["![^[ [^a %% b]\n", "![ [^a %% b]\n", "^[ [x][k %% b]\n"] {
        for lines in [1, 12, 60] {
            let at = line.find(" %%").expect("comment");
            let expected: Vec<_> = (0..lines)
                .map(|n| u32::try_from(n * line.len() + at).expect("offset"))
                .collect();
            assert_eq!(starts(&line.repeat(lines)), expected, "{lines} of {line:?}");
        }
    }
}

#[test]
fn at_the_depth_cap_the_label_closes_the_note() {
    let open = |marks: usize| "[".repeat(marks);
    for (marks, expected) in [(198, 1), (199, 0), (200, 1)] {
        assert_eq!(
            starts(&format!("{} ^[ [^a %% b]", open(marks))).len(),
            expected,
            "{marks}"
        );
    }
    // The first caret pair closes the note, so the last one stands outside.
    assert_eq!(
        starts(&format!("{} ^[[^c]^[[^b][^a %% b]", open(199))).len(),
        1
    );
    // The star took the last entry, so the note opened with one left.
    assert_eq!(
        starts(&format!("{} ^[[^a %%\n*[^a %% b]", open(198))).len(),
        1
    );
    // The first pair closes a note, which keeps its entry in another read.
    let notes = "^[^[".repeat(100);
    assert_eq!(starts(&format!("{notes}][x][ %%]\n![ %%][]]")), [0; 0]);
    // Each line opens two entries.
    assert_eq!(starts(&"![^[ [^a %% b]\n".repeat(120)).len(), 99);
}

#[test]
fn what_closes_around_the_label_still_decides() {
    // At the depth cap `[x]` opens nothing, so its `]` closes the note.
    let capped = format!("{} ^[ [^a %% b] [x]", "[".repeat(199));
    for source in [
        // The note closes below, so the caret pair in it is a bracket.
        "^[ [^a %% b]\n]",
        // The image closes below and takes the brackets as alt text.
        "![ [^a %% b]\n](u)",
        // The caret pair is a bracket with a link tail, so the note closes on the last line.
        "^[n [^a %% b]\n]\n[^a %% b](u)\n]",
        // The second comment settles, and the image closes behind it.
        "![ [x][k %% b]\n %% b]]\n](u)",
        // The bracket of the last line is no opener, so its tail makes the image.
        "![b [x][k %% b]\n\\[^a %% b](u)",
        // The link tail takes the last `[`, so the note closes.
        "^[ [^a %% b](u[) ]",
        // The text behind the label closes the note.
        "^[ [^a %% b] ]",
        // A label over two lines takes brackets of the next line, so the note closes.
        "^[ [^a[ %% b]\n[x][k\n[[x] ]",
        // The brackets in a link destination do not pair, so the image closes.
        "![ [x][k %% b]\n%% ]]\n[x](a]b[)](u)",
        // The note closes only without the comment. Then `[^c]` is a bracket and `[x]` its label.
        "^[[^c][x][k %% b]\n]",
        "^[ ^[ ][x][k %% b]\n]",
        // And here the brackets are the title of a link.
        "^[[^c](u \"[x][k %% b]\")\n]",
        // The note never closed in the first read.
        "^[[^c]([)[^a %% b]\n]",
        "^[[^a %% b]\n![^[[]][[]]]",
        &capped,
    ] {
        assert_eq!(starts(source), [0; 0], "{source:?}");
    }
    // A link in a note may have a label.
    assert_eq!(starts("^[ [x][k %% b]\n]"), [8]);
    assert_eq!(starts("^[[^c] [x][k %% b]\n]"), [12]);
}

#[test]
fn what_the_comment_opens_in_a_note_still_decides() {
    for source in [
        // As text the comment opens an image, which the next comment closes behind the label.
        "^[ [^a %% ![a[b]\nb %% ](u)",
        "^[[^a %% b ![a[b]\n %% ](u)",
        "^[ [^a %% (u) *![a[b] \n%% ](u)",
        // The backtick changes nothing.
        "^[ [^a %% *c ![`[]\n> %% x ][k]",
    ] {
        assert_eq!(starts(source), [0; 0], "{source:?}");
    }
    // The bracket pair of the image is complete, so the next comment closes nothing.
    assert_eq!(starts("^[ [^a %% ![b]\n %% ](u)"), [6]);
    // Outside a note the label takes the opener.
    assert_eq!(starts("[^a %% ![a[b]\nb %% ](u)"), [3]);
}

#[test]
fn comments_that_may_open_something_take_no_read_from_the_others() {
    // The brace may open something, so each of these asks for a read.
    let many = "[^a %% {b]\n".repeat(40);
    let long = "a ".repeat(170);
    for (last, expected) in [
        (format!("[^k\n{long}\nfoo %% b!]"), 41),
        (format!("[^k\n{long}\nfoo %% b!]\n x %% ]"), 41),
        (format!("[x {long}\ny][k %% b!]"), 41),
        (format!("[x y][k {long}\nfoo %% b!]"), 41),
        // The image takes the label, but its closer stands too far below for a short read.
        (
            format!("[^k {{c %% ![a[b]\nb %% [x]\n{long}\nc %% ](u)"),
            40,
        ),
        // The second bracket closes the note.
        (format!("[^k {long}\nfoo %% b]]"), 40),
        ("[^k a\nfoo %% b]]".to_owned(), 40),
    ] {
        assert_eq!(
            starts(&format!("^[ {many}{last}")).len(),
            expected,
            "{last:?}"
        );
    }
}

#[test]
fn a_comment_is_judged_alike_however_many_stand_in_front() {
    let long = "a ".repeat(170);
    for (copy, each) in [
        // The comment opens an image, which the next comment closes.
        ("^[ [^a %% ![a[b]\nb %% ](u)\n".to_owned(), 0),
        ("^[ [x][k %% ![a[b]\nb %% ]](u)\n".to_owned(), 1),
        (format!("^[ [^a\n{long}\nc %% ![a[b]\nb %% ](u)\n"), 0),
        // The image is complete in the comment.
        ("^[ [^a %% ![b]\n %% ](u)\n".to_owned(), 1),
        (format!("^[ [^a\n{long}\nc %% ![b]\n %% ](u)\n"), 1),
        // The closing bracket stands far below.
        (format!("^[ [^a %% ![a[b]\n{long}\nb %% ](u)\n"), 0),
        // An atom that ends far below holds the image opener, unless a comment-only line ends it.
        (format!("^[ [^a %% {{% ![a[b]\nb %% ](u)\n{long}%}}\n"), 1),
        (format!("^[ [^a %% {{# ![a[b]\nb %% ](u)\n{long}#}}\n"), 1),
        (
            format!("^[ [^a %% {{% ![a[b]\nb %% ](u)\n%% c\n{long}%}}\n"),
            0,
        ),
        // The atom ends in a comment, which goes on behind it where no atom is read.
        (
            format!("^[ [^a %% {{% b ]\nb %% ]\n{long}\nx %% %}} b ]\n"),
            1,
        ),
        (
            format!(
                "^[ [^a %% {{% ![a[b]\nb %% ]\n{}\nx %% %}}](u)\n",
                "x".repeat(300)
            ),
            1,
        ),
        // The image opener makes the percent signs below text, so the brace behind them opens.
        (format!("^[ [^a %% ![a[b]\nb %% {{% ](u)\n{long}%}}\n"), 1),
        // An attribute block and an empty pair are no editorial comment.
        (
            format!("^[ [^a %% {{#id}} {{% ![a[b]\nb %% ](u)\n{long}%}}\n{long}\n#}}\n"),
            1,
        ),
        (
            format!("^[ [^a %% {{##}} {{% ![a[b]\nb %% ](u)\n{long}%}}\n{long}\n#}}\n"),
            1,
        ),
    ] {
        // The budget of the exact reads is used up after 16.
        for copies in [1, 20] {
            assert_eq!(
                starts(&copy.repeat(copies)).len(),
                each * copies,
                "{copies} of {copy:?}"
            );
        }
    }
}

#[test]
fn an_atom_far_below_hides_its_brackets_however_many_stand_in_front() {
    let long = "x".repeat(300);
    let lines = "xxx yyy zzz aaa bbb\n".repeat(16);
    for copy in [
        // The bracket in an address, a destination or a cross-reference closes no image.
        format!("^[ [^a %% ![a[b]\nb %% <http://a/]>\nc %% {{% ](u)\n{long}%}}\n"),
        format!("^[ [^a %% ![a[b]\nb %% [x](a]b)\nc %% {{% ](u)\n{long}%}}\n"),
        format!("^[ [^a %% ![a[b]\nb %% </#a]>\nc %% {{% ](u)\n{long}%}}\n"),
        // One atom ends far below the other.
        format!("^[ [^a %% ![a[b]\nb %% {{% ](u)\n{long}%}}\nc %% {{% ](u)\n{long}%}}\n"),
        format!("^[ [^a %% ![a[b]\nb %% {{% ](u)\n{lines}%}}\nc %% {{# ](u)\n{lines}#}}\n"),
        // The signs in an address and a destination open nothing.
        format!("^[ [^a %% ![a[b]\nb %% <http://a/{{%> {{# ](u)\n{lines}#}}\n"),
    ] {
        for copies in [1, 18] {
            assert_eq!(
                starts(&copy.repeat(copies)).len(),
                copies,
                "{copies} of {copy:?}"
            );
        }
    }
    // The open brackets reach the depth cap in front of the last copies.
    let copy = format!("^[ [^a %% ![a[b]\nb %% {{% ](u)\n{lines}%}}\nc %% {{# ](u)\n{lines}#}}\n");
    assert_eq!(starts(&copy.repeat(52)).len(), 52);
}

#[test]
fn a_comment_is_reported_once_the_reads_of_its_atoms_run_out() {
    // Each comment opens an atom that ends behind the last one.
    let many = "[^a %% {% b]\n".repeat(60);
    assert_eq!(
        starts(&format!("^[ {many}{}\n%}}\n", "x".repeat(300))).len(),
        60
    );
}

#[test]
fn a_comment_behind_no_label_opener_is_not_reported_once_the_reads_run_out() {
    let many = "\\[^a %% b] {% x\n".repeat(60);
    assert_eq!(starts(&format!("^[ {many}%}}")), [0; 0]);
}

#[test]
fn atoms_that_follow_each_other_do_not_use_up_the_reads() {
    // The backticks of each line close those of the line above.
    for ticks in ["`", "``"] {
        let copy = format!("^[ [^a %% ![a[b] {ticks} ](u)\n");
        for copies in [20, 52, 80] {
            assert_eq!(starts(&copy.repeat(copies)), [0; 0], "{copies} of {copy:?}");
        }
    }
}

#[test]
fn a_read_past_the_budget_finds_what_stands_far_from_the_comment() {
    let long = "x".repeat(300);
    let gap = " ".repeat(280);
    for (copy, each) in [
        // The comment stands on a line of its own, which ends no atom once it is text.
        (format!("{{% z [^a\n%% b]\n{long}\n%}}\n"), 0),
        (format!("{{# z [^a\n%% b]\n{long}\n#}}\n"), 0),
        // The text to read starts inside a run of spaces.
        (format!("q{gap}x [^a\n%% b]\n"), 1),
        (format!("^[ q{gap}x [^a *b*\nc %% `b]\n"), 1),
        // The label starts far above such a line.
        (format!("[^q {long}\n%% b]\n"), 1),
        (format!("^[ [x {long}\ny][k %% ![b]\n"), 1),
        // The bracket that closes the image stands far below.
        (format!("^[ [^a %% ![a[b]\n{long}\nb ](u)\n"), 0),
        (
            format!("^[ [^a %% ![a[b] {{% c]\n{long}%}} d\n{long}\nb %% ](u)\n"),
            0,
        ),
        // The first pass needs the end of the editorial comment, which the code span hides in the last.
        (
            format!(
                "^[[^a %% `b]\nx %% {{% ](u)\n{long}%}}{{# b ]\n{long}#}}\nc [x](`u)``c ](u)\n{long}\n``\n"
            ),
            1,
        ),
    ] {
        for copies in [1, 20] {
            assert_eq!(
                starts(&copy.repeat(copies)).len(),
                each * copies,
                "{copies} of {copy:?}"
            );
        }
    }
}

#[test]
fn a_note_that_closes_far_below_is_read_to_its_end() {
    // Each of these takes one of the exact reads.
    let many = "[^a\n%% b]\n".repeat(16);
    let long = "x".repeat(300);
    for copy in [
        // The closer stands far below the end of the atom.
        format!("^[ [^a %% b] {{% ]\nx ]\n{long}%}}\n{long}\n]\n"),
        // The next bracket stands in an atom that is complete.
        format!("^[ [^a %% b] {{% ]\n{long} ] %}}\n{long}\n]\n"),
        format!("^[ [^a %% b] {{# ] #}}\n{long}\n]\n"),
        format!("^[ [^a %% b] `]`\n{long}\n]\n"),
        format!("^[ [^a %% b] <http://a/]>\n{long}\n]\n"),
        // It closes a bracket of its own.
        format!("^[ [^a %% b] [c]\n{long}\n]\n"),
        format!("^[ [^a %% b] [c](d)\n{long}\n[e]\n{long}\n]\n"),
        format!("^[ [q [^a %% b] ]\n{long}\n]\n"),
        // The image takes the label as alt text.
        format!("![ [^a %% b] `]`\n{long}\n](u)\n"),
    ] {
        assert_eq!(starts(&copy), [0; 0], "{copy:?}");
        for copies in [1, 20, 60] {
            let found = starts(&format!("{many}{}", copy.repeat(copies))).len();
            assert_eq!(found, 16, "{copies} of {copy:?}");
        }
    }
}

#[test]
fn a_note_that_the_first_read_took_as_text_is_open_in_a_short_read_too() {
    let many = "[^a\n%% b]\n".repeat(16);
    let long = "x\n".repeat(150);
    for copy in [
        // The comment hides its bracket, so the next one closes the label instead of the note.
        format!("^[ {long}[^a %% b]\n]\n"),
        format!("^[ {long}[^a %% b]\n](u)\n"),
        // An earlier label that its comment cut is a bracket only once the note stays.
        format!("^[ [^a %% b]\n{long}[^c %% d]\n](u)\n"),
        // Read for the first time, the note closes in front of the second label.
        format!("^[ {long}[^{{#]#}}]{long}[^a %% b]\n]\n"),
    ] {
        assert_eq!(starts(&copy), [0; 0], "{copy:?}");
        for copies in [1, 3] {
            let found = starts(&format!("{many}{}", copy.repeat(copies))).len();
            assert_eq!(found, 16, "{copies} of {copy:?}");
        }
    }
}

#[test]
fn a_short_read_opens_again_what_a_second_read_may_see() {
    let many = "[^a\n%% b]\n".repeat(16);
    let (long, words) = ("x\n".repeat(150), "a ".repeat(160));
    let wide = "x".repeat(300);
    for (copy, each) in [
        // An earlier cut label takes one of the brackets once the note stays.
        (format!("^[ [^c[d] ] [^e %% f\n{long}{long}[^a %% b]]\n"), 1),
        (
            format!("^[ [^c %% d]\nq ]\n[^e %% f]\n{long}{long}[^a %% b]]\n"),
            2,
        ),
        // In alt text the bracket in the first comment closes its label.
        (format!("![[^c %% ]\n[{words}[][k %% ]](u)\n"), 2),
        // A note in a note is a bracket, but not for the first pass.
        (format!("{words}^[ ^[ [^a {long}b %% c] [\n]]\n"), 0),
        (format!("^[ ^[\n{long}{long}[^a %% c] [\n]]\n"), 0),
        // The bracket that makes the label one stands below the first stretch.
        (format!("^[ ![ [x][k\n%% b] [^c `]`\n](u) {wide}\n]\n"), 1),
        // The line of the comment ends the atom far above only while it is a comment.
        (format!("{{% {long}{long}[^a\n%% b]%}}\n"), 0),
        (format!("{{# {long}{long}[^a\n%% b]#}}\n"), 0),
        (format!("` {long}{long}[^a\n%% b]`\n"), 0),
        // The note closed in front of the label while its caret pair opened.
        (format!("^[[^a[b]] {long}{long}[^a %% ![a[b]\n]]\n"), 1),
        (format!("^[[[^a[b]] {wide}\n{wide}\n[^a %% b]\n]\n"), 0),
        (format!("^[:x[[^a[b]] {wide}\n{wide}\n[^a %% b]\n]\n"), 0),
        (
            format!("^[q ^[[^a[b]] {wide}\n{wide}\n[^a %% b]\n]\n[^z %% ]]\n"),
            1,
        ),
        (
            format!("^[[^a[b]] see [q [^a[b]] {wide}\n{wide}\n[^a %% b]\n]\n"),
            1,
        ),
        (
            format!(
                "^[[^a[b]] {}{long}{long}[^a %% b]{}\n",
                "[^a[b] ".repeat(9),
                "]".repeat(9)
            ),
            1,
        ),
        // As brackets the label stays open, since an atom hides its closer.
        (format!("^[[^a[b]] [^c{{# ]#}} {long}{long}[^a %% b]]\n"), 1),
        (format!("^[[^a[b]] [^c` ]` {long}{long}[^a %% b]]\n"), 1),
        (
            format!("^[q [^k `c]` d] [^n {{.a}} {{% ] %}}\n{long}{long}[^a %% x]\nx]\n"),
            1,
        ),
        // The brackets of the first comment pair in alt text.
        (
            format!("^[ ![ [^c %% [b]\n{long}{long}[x][k %% b]](u)]\n"),
            2,
        ),
        // As alt text the first comment opens the label that holds the second one.
        (format!("![x %%][k\n{long}{long}[^a %% b] [\n]](u)\n"), 1),
        // At the depth cap one entry is left for the note.
        (
            format!("^[ {}\n{long}[^a %% b]\n]\n", "{=q ".repeat(197)),
            0,
        ),
    ] {
        assert_eq!(starts(&copy).len(), each, "{copy:?}");
        let found = starts(&format!("{many}{copy}")).len();
        assert_eq!(found, 16 + each, "{copy:?}");
    }
}
