//! C2-I-089, C2-I-118: how a note reads does not depend on how many notes that never close stand in
//! front of it (carve#8599).

const PAIR: &str = "^[![^[[^][^] %%]\n![[^] %%](u)\n";
const ALONE: &str = "^[<img src=\"u\" alt=\"^[[^][^] %%]\n![[^] %%\">";
const NOTE: &str = "role=\"doc-noteref\"";

fn render(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

fn paragraph(line: &str, count: usize) -> String {
    format!("<p>{}</p>", vec![line; count].join("\n"))
}

#[test]
fn each_pair_of_lines_reads_as_alone() {
    for count in [1, 99, 100, 800, 3200] {
        for percents in ["%%", "aa"] {
            let source = PAIR.replace("%%", percents).repeat(count);
            let html = paragraph(&ALONE.replace("%%", percents), count);
            assert!(render(&source) == html, "{count} pairs with {percents}");
        }
    }
}

/// The code span of the first note hides the `^[` of the second, but not that of the third.
#[test]
fn an_atom_hides_a_note_from_the_one_in_front() {
    let line = ":n[^[[^a`]\n";
    assert_eq!(render(&line.repeat(99)), paragraph(line.trim_end(), 99));
}

/// CC-8872: one entry is left for the last note, so the `[` in it is text and the `]` closes it.
#[test]
fn a_note_with_no_room_for_the_bracket_in_it_closes() {
    let html = render(&":n[^[[^a`]\n".repeat(100));
    assert_eq!(html.matches(NOTE).count(), 1);
    assert!(html.contains("<p>[^a`<a"), "{html}");
}

/// In the note in front the code span hides the extension, so the shared `]` takes a link tail there.
#[test]
fn a_reading_is_not_taken_over_where_a_bracket_closes_something_else() {
    let html = render("x ^[[^`] ^[:n[`](])\n");
    assert!(html.contains("x ^[[^`] <a id=\"fnref1\""), "{html}");
}

#[test]
fn delimiters_without_room_in_the_note_in_front_count() {
    let html = render(&format!("x {} ^[[^[] ^[*a[x]\n", "[".repeat(197)));
    assert!(html.contains("<p>*a[x<a"), "{html}");
}

/// The first note has no room for the extension, so its bracket takes a link tail there but not in
/// the second note.
#[test]
fn an_extension_that_finds_room_in_a_later_note_closes_the_note() {
    let html = render(&format!("x {} ^[[^x[] ^[a :n[b](])\n", "[".repeat(197)));
    assert_eq!(html.matches(NOTE).count(), 1, "{html}");
}

/// Each pass shows one more note here, and the last one forms in the last pass.
#[test]
fn a_caret_pair_in_a_note_is_text_where_the_passes_end() {
    for count in [6, 7] {
        let html = render(&format!("{}^[a ^[b]]`\n", "^[[^`]]`".repeat(count)));
        assert_eq!(html.matches(NOTE).count(), 1, "{count} notes in front");
        assert!(html.contains("<p>a ^[b]<a href=\"#fnref1\""), "{html}");
    }
    let html = render(&format!("{}^[[^c]]`\n\n[^c]: n\n", "^[[^`]]`".repeat(7)));
    assert_eq!(html.matches(NOTE).count(), 1, "{html}");
    assert!(html.contains("<p>[^c]<a href=\"#fnref1\""), "{html}");
}

/// A star that closes past the cap frees an entry, and the next note takes it.
#[test]
fn notes_go_on_forming_past_the_cap() {
    let html = render(&"^[^[*[^]".repeat(230));
    assert_eq!(html.matches(NOTE).count(), 131, "{html}");
}

/// The record cannot tell of the last note, whose extension has no room in those in front, and
/// their own reads use up what the notes may take.
#[test]
fn a_note_that_only_its_own_read_tells_of_is_not_text() {
    let html = render(&format!("x{} ^[[^x[] ^[a :n[b](])\n", " ^[".repeat(197)));
    assert_eq!(html.matches(NOTE).count(), 1, "{html}");
}
