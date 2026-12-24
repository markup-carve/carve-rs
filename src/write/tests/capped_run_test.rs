use super::*;
use crate::api::{Carve, ImportFormat, ImportOptions};

/// carve#6474: `n` brackets, a link and a pipe, a line break, `| x |` and `n` brackets more.
fn brackets(n: usize) -> String {
    let run = "[".repeat(n);
    format!("{run}x [[t](/v)]|\n| x |{run}a\n")
}

fn import(
    src: &str,
    format: ImportFormat,
) -> Result<(String, usize, usize), Box<dyn std::error::Error>> {
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let out = Carve::new().import_document(src, &ImportOptions::new(format))?;
    let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
    Ok((out.source, out.diagnostics.len(), parses))
}

#[test]
fn bracket_runs_past_the_depth_cap_take_a_few_rounds() -> Result<(), Box<dyn std::error::Error>> {
    for format in [ImportFormat::Markdown, ImportFormat::Djot] {
        assert_eq!(
            import(&brackets(8), format)?.0,
            brackets(8).replace("| x |", "\\| x |")
        );
        for n in [400, 1600] {
            let (source, losses, parses) = import(&brackets(n), format)?;
            assert_eq!(losses, 0);
            assert!(parses < 40, "{parses} read-back parses at n = {n}");
            // The run keeps its first bracket and those from the depth cap on escaped, as one round each did.
            let first = source.lines().next().unwrap_or("");
            assert!(first.starts_with("\\[["));
            assert!(first.ends_with("x \\[[t](/v)]|"));
        }
        let (source, losses, _) = import(&brackets(4000), format)?;
        assert_eq!(losses, 0);
        assert!(source.contains("[t](/v)]|"));
    }
    Ok(())
}

/// carve-rs#5816: a bracket run past the depth cap split by a space or a line, then a link, and the nightly fuzz shape
/// whose second run reaches the cap only across lines. The kind rescue walked them one bracket per parse.
#[test]
fn split_capped_runs_take_a_few_rescue_rounds() -> Result<(), Box<dyn std::error::Error>> {
    for (a, b) in [(150, 100), (300, 300), (1200, 100), (2000, 2000)] {
        let src = format!("{} {}[a](x)", "[".repeat(a), "[".repeat(b));
        let (source, _, parses) = import(&src, ImportFormat::Gfm)?;
        assert!(parses < 60, "{parses} read-back parses at {a} and {b}");
        // As the rounds stop: the first bracket and those from the depth cap on take the backslash.
        assert_eq!(source.matches("\\[").count(), a + b - 199, "at {a} and {b}");
        assert!(source.trim_end().ends_with("\\[[a](x)"));
    }
    let run = |n: usize| "[".repeat(n);
    let fuzz = format!(
        "{}\u{1}:: T\n: ![a](x.png){}\u{1}::{} T{}\n: {}![a](x.png{}){}",
        run(1131),
        run(3952),
        run(462),
        run(261),
        run(240),
        run(35),
        run(85)
    );
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let out = Carve::new().import_document(&fuzz, &ImportOptions::new(ImportFormat::Gfm))?;
    let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
    assert!(parses < 120, "{parses} read-back parses");
    let codes: Vec<_> = out
        .diagnostics
        .iter()
        .map(|entry| entry.code.as_str())
        .collect();
    assert!(!codes.contains(&"writer-refused"), "{codes:?}");
    assert!(!out.source.is_empty());
    Ok(())
}

/// carve-rs#6229: `n` literal brackets around a strong, beside a bracket that a span closer behind them would close.
fn nest(n: usize) -> String {
    let around = |text: &str| format!("{}{text}{}", "[".repeat(n), "]".repeat(n));
    format!(
        "{}\n|=<a|\nSee </#fig-x-a>.\n{}\n|= A |= B |\n|={{>^}} A |\n\n> ![a](a.png)",
        around("*/}^[x]"),
        around("*a*")
    )
}

/// The rescue asked for one `[` or `]` per parse, by turns, so a nest took two parses per level.
#[test]
fn nested_literal_brackets_take_a_few_rescue_rounds() -> Result<(), Box<dyn std::error::Error>> {
    for n in [12, 100, 400, 1600] {
        let (source, _, parses) = import(&nest(n), ImportFormat::Html)?;
        assert!(parses < 80, "{parses} read-back parses at depth {n}");
        let line = source.lines().nth(2).unwrap_or("");
        assert_eq!(
            line,
            format!("{}\\*a*{}", "\\[".repeat(n), "\\]".repeat(n)),
            "at depth {n}"
        );
    }
    Ok(())
}

/// Two nests on one line walk one behind the other.
#[test]
fn two_nests_on_one_line_take_a_few_rescue_rounds() -> Result<(), Box<dyn std::error::Error>> {
    let src = format!(
        "[[[y]]]\n|=<a|\nSee </#fig-x-a>.\n{}x{} {}y{}\n|= A |= B |\n\n> ![a](a.png)",
        "[*".repeat(60),
        "*]".repeat(60),
        "[".repeat(75),
        "]".repeat(75)
    );
    let (source, _, parses) = import(&src, ImportFormat::Html)?;
    assert!(parses < 80, "{parses} read-back parses");
    assert!(source.starts_with("[[[y]]]\n"), "{source}");
    let expected = format!(
        "{}x*{}\\] {}y{}",
        "\\[\\*".repeat(60),
        "\\]\\*".repeat(59),
        "\\[".repeat(75),
        "\\]".repeat(75)
    );
    assert_eq!(source.lines().nth(2), Some(expected.as_str()));
    Ok(())
}

/// The jump over the rounds of one nest leaves the brackets of the next one to its own rounds.
#[test]
fn a_walk_stops_at_the_end_of_its_nest() -> Result<(), Box<dyn std::error::Error>> {
    let src = format!(
        "|= A |= B | <b>q</b> [ |=<a| <b>q</b> x {}`c`{} {}{{^a{} See </#fig-x-a>. <p>",
        "[*".repeat(210),
        "*]".repeat(207),
        "[".repeat(204),
        "]".repeat(204)
    );
    let (source, _, parses) = import(&src, ImportFormat::Html)?;
    assert!(parses < 80, "{parses} read-back parses");
    assert!(source.contains(&"[".repeat(100)), "{source}");
    Ok(())
}

/// Past the depth cap a nest reads back where its bare `[` come down to the cap, so no jump goes past that place.
#[test]
fn a_walk_past_the_depth_cap_stops_where_the_nest_reads_back()
-> Result<(), Box<dyn std::error::Error>> {
    for (open, close, n) in [("[a", "]", 800), ("[*", "*]", 230), ("[*", "*]", 420)] {
        let src = format!(
            "<span class=\"a\">x</span> <span class=\"b\">{}v{}</span>",
            open.repeat(n),
            close.repeat(n)
        );
        let (source, _, parses) = import(&src, ImportFormat::Html)?;
        assert!(parses < 160, "{parses} read-back parses for {open} at {n}");
        assert_eq!(source.matches("\\[").count(), n - 200, "{open} at {n}");
        assert_eq!(source.matches("\\]").count(), n - 199, "{open} at {n}");
    }
    Ok(())
}

/// A jump that does not hold leaves no count of its trials behind: a `>` that interrupts nothing stays bare, as the
/// rounds write it. Directly behind the row it starts a quote in the bare parse and takes the backslash.
#[test]
fn a_rejected_jump_changes_no_later_line() -> Result<(), Box<dyn std::error::Error>> {
    for (lines, written) in [("||\ny\n> a", "\\||\ny\n> a"), ("||\n> a", "\\||\n\\> a")] {
        let src = format!("<span class=\"a\">[[[x]]]]\n{lines}</span>");
        let (source, _, _) = import(&src, ImportFormat::Html)?;
        let expected = format!("[\\[\\[\\[x\\]\\]\\]\\]\n{written}]{{.a}}\n");
        assert_eq!(source, expected);
    }
    Ok(())
}

/// carve#8675: `n` literal braces before strongs, in the content of a span that a brace of its own ran past.
fn braces(n: usize, piece: &dyn Fn(usize) -> String) -> String {
    let line: String = (0..n).map(piece).collect();
    format!("|=<a|\nSee </#fig-x-a>.\n{line}\n|= A |= B |\n|={{>^}} A |\n\n> ![a](a.png)")
}

/// The rescue asked for one `{` per parse, from the last text of the span to the first.
#[test]
fn literal_braces_take_a_few_rescue_rounds() -> Result<(), Box<dyn std::error::Error>> {
    for open in ["{=x", "{^a", "{*b", "{--", "a {.k", "{_u", "{=x {^a"] {
        let piece = |k: usize| format!("{}{open} <b>q</b> ", "w".repeat(k * 7 % 5));
        let (_, _, few) = import(&braces(320, &piece), ImportFormat::Html)?;
        let (source, losses, many) = import(&braces(1280, &piece), ImportFormat::Html)?;
        // Marks that nest reach the depth cap, and the jump bisects its way to that place.
        assert!(few < 40, "{few} read-back parses for {open}");
        assert!(many <= few + 8, "{few} parses, then {many} for {open}");
        let line = source.lines().nth(1).unwrap_or("");
        assert_eq!(line.matches('{').count(), line.matches("\\{").count());
        assert_eq!(losses, import(&braces(2, &piece), ImportFormat::Html)?.1);
    }
    let (source, _, _) = import(&braces(2, &|_| "{=x <b>q</b> ".into()), ImportFormat::Html)?;
    assert_eq!(
        source,
        "\\|=[.\n\\{=x *q* \\{=x *q*\n\\|= A |= B |\n\\|=\\{>^} A |\n\\> !\\[a\\](a.png)]{see}\n"
    );
    Ok(())
}

/// carve#8683: the rescue goes from strong to strong, one literal brace per parse, over line breaks and words at uneven
/// places. Each strong asks for its last brace first, and the tags and the braces per tag may change on the way.
#[test]
fn a_walk_from_node_to_node_takes_a_few_rescue_rounds() -> Result<(), Box<dyn std::error::Error>> {
    let shapes: [&[&str]; 5] = [
        &["{=x <b>*}</b>"],
        &["{=x <b>*} {=y</b>"],
        &["{=x <b>{=y {^z</b>"],
        &["[<b>_} {=y {^z</b>", "{--<sub>{=y</sub>"],
        &["{=x <s>[{=y</s>", "{_u <b>{=y {^z</b>", "x <i>]</i>"],
    ];
    for items in shapes {
        let piece = |k: usize| {
            let uneven = (k * k * 7 + k * 3) % 11;
            let item = items.get(uneven % items.len()).unwrap_or(&"");
            let gap = ["\n", " ", " w ", "\nxy "].get(uneven % 4).unwrap_or(&"");
            format!("{item}{gap}")
        };
        let (_, _, few) = import(&braces(60, &piece), ImportFormat::Html)?;
        let (source, _, many) = import(&braces(240, &piece), ImportFormat::Html)?;
        assert!(few < 80, "{few} read-back parses for {items:?}");
        assert!(many <= few + 24, "{few} parses, then {many} for {items:?}");
        let braces = source.matches("{=y").count();
        assert_eq!(source.matches("\\{=y").count(), braces, "{items:?}");
    }
    let items = ["\n", " ", ""].map(|gap| format!("{{=x <b>*}}</b>{gap}"));
    let (source, _, _) = import(
        &braces(3, &|k| items.get(k).cloned().unwrap_or_default()),
        ImportFormat::Html,
    )?;
    let expected = "\\|=[.\n\\{=x {*\\*}*}\n\\{=x {*\\*}*} \\{=x {*\\*}*}\n\\|= A |= B |\n\\|=\\{>^} A |\n\\> !\\[a\\](a.png)]{see}\n";
    assert_eq!(source, expected);
    Ok(())
}

/// A character no round asks for stays bare inside such a walk: a backslash too many would read back as well.
#[test]
fn a_walk_leaves_other_characters_bare() -> Result<(), Box<dyn std::error::Error>> {
    let item = "{=x <b>*}</b> ";
    for loose in ["*", "* *", "<b>q * r</b>", "a*b"] {
        for (before, behind) in [(3, 2), (7, 9), (20, 20)] {
            let src = format!(
                "<span class=k>.\n{}{loose} {}\n||\nx</span>",
                item.repeat(before),
                item.repeat(behind)
            );
            let (source, _, _) = import(&src, ImportFormat::Html)?;
            let asked = source.matches("{*\\*}*}").count();
            assert_eq!(asked, before + behind, "{source}");
            assert_eq!(source.matches("\\*").count(), asked, "{source}");
        }
    }
    Ok(())
}
