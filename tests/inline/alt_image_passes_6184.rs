//! C2-I-074: a `%%` in the alt text of an image is source, however many passes the content takes
//! and wherever a bracket meets the depth cap (carve-rs#6184).

fn html(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

const IMAGE: &str = "<img src=\"u\" alt=\"a [^ %% b] c\">";

#[test]
fn many_comments_behind_a_note_lose_no_image() {
    for count in [8, 10, 40, 400] {
        let shown = html(&format!(
            "x ^[n] ![a [^ %% b] c](u){}",
            "\nx ![ %% hi".repeat(count)
        ));
        assert!(shown.contains(IMAGE), "{count}: {shown}");
        assert_eq!(shown.matches("\nx ![").count(), count);
        assert!(!shown.contains("hi"), "{shown}");
    }
}

#[test]
fn comments_that_hold_markup_lose_no_image() {
    for comment in ["see [d]", "^[ d", "`d", "{% d"] {
        let shown = html(&format!(
            "x ^[n] ![a [^ %% b] c](u){}",
            format!("\nx ![ %% {comment}").repeat(12)
        ));
        assert!(shown.contains(IMAGE), "{comment}: {shown}");
    }
}

#[test]
fn a_bracket_at_the_depth_cap_loses_no_image() {
    for capped in ["[".repeat(201), format!("{}![", "[".repeat(200))] {
        assert_eq!(
            html(&format!("x ![a [^ %% b] c](u) {capped}")),
            format!("<p>x {IMAGE} {capped}</p>")
        );
    }
}

#[test]
fn a_note_and_a_refused_opener_stay_text_past_the_draft_passes() {
    // Later passes are drafts: the nodes of the last one still reach the tree.
    let openers = "![a [^".repeat(6);
    let shown = html(&format!("x `c` *b* {openers}![ %% ](u) :s: <https://e.x>"));
    assert_eq!(
        shown,
        format!(
            "<p>x <code>c</code> <strong>b</strong> {openers}<img src=\"u\" alt=\" %% \"> :s: \
             <a href=\"https://e.x\">https://e.x</a></p>"
        )
    );
}

#[test]
fn more_comments_than_exact_reads_change_no_image_behind_them() {
    let comments = "x ![ %% ^[ see [d]\n".repeat(40);
    let shown = "x ![\n".repeat(40);
    // Long enough that the free reads run out.
    let filler = "word ".repeat(1000);
    for (tail, tail_shown) in [
        ("x ![a [^ %% ](u)", "x ![a [^"),
        (
            "x ![ %% hidden {%\ny ![ %% ](u) end %}",
            "x ![\ny <img src=\"u\" alt=\" %% \"> end %}",
        ),
        ("x ![a [^ %% b] c](u)", &format!("x {IMAGE}")),
    ] {
        assert_eq!(
            html(&format!("{filler}\n{comments}{tail}")),
            format!("<p>{}\n{shown}{tail_shown}</p>", filler.trim_end())
        );
    }
}

#[test]
fn an_image_that_comments_hide_or_change_past_the_exact_reads_is_kept() {
    let hidden = format!("x ![ %% {{# {}\n", "a".repeat(120)).repeat(16);
    let shown = html(&format!("{hidden}x ![ %% {{% #}}\ny ![ %% ](u) end %}}"));
    assert!(
        shown.ends_with("\ny <img src=\"u\" alt=\" %% \"> end %}</p>"),
        "{shown}"
    );
    let changed = format!("x ![ %% {{% {}\n", "a".repeat(245)).repeat(8);
    let shown = html(&format!("{changed}x ![ %% ^[ %}}\ny ![[^[] %% ](u)]"));
    assert!(
        shown.ends_with("\ny <img src=\"u\" alt=\"[^[] %% \">]</p>"),
        "{shown}"
    );
}

#[test]
fn a_titled_link_in_a_failed_destination_is_kept() {
    let link = "<a href=\"u\" title=\"title\">y</a>";
    assert_eq!(html("[x]([y](u \"title\")"), format!("<p>[x]({link}</p>"));
    assert_eq!(
        html("[w]([x]([y](u \"title\")"),
        format!("<p>[w]([x]({link}</p>")
    );
}
