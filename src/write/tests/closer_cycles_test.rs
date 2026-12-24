use super::*;
use crate::api::{Carve, ImportFormat, ImportOptions};

fn import(html: &str) -> Result<(String, usize, usize), Box<dyn std::error::Error>> {
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let out = Carve::new().import_document(html, &ImportOptions::new(ImportFormat::Html))?;
    let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
    let losses = out
        .diagnostics
        .iter()
        .filter(|found| format!("{:?}", found.code).contains("Unspellable"))
        .count();
    Ok((out.source, losses, parses))
}

const LABEL: &str = "\n|= A |= B |\n|={>^} A |\n\n> ![a](a.png)";

/// carve#8746: the rounds behind one literal brace and several closers repeat with a cycle, whose rounds may ask for a
/// different number of characters each.
#[test]
fn a_brace_with_several_closers_takes_a_few_rescue_rounds() -> Result<(), Box<dyn std::error::Error>>
{
    let strong = "<b>*}</b> ";
    let strike = "<s>~}</s> ";
    let emphasis = "<em>/}</em> ";
    let items = [
        strong.repeat(4),
        [strong, strike, strong].concat(),
        [strong, strike, emphasis, strong].concat(),
        [strong, strike, strong, "{~y ", strike, strong, emphasis].concat(),
        [strong, ". ", strike, "\n"].concat(),
    ];
    for item in &items {
        for (open, close) in [("<p>", "</p>"), ("|=<a|\nSee </#f>.\n", LABEL)] {
            let html = |n: usize| format!("{open}{}{close}", format!("{{=x {item}").repeat(n));
            let (source, losses, few) = import(&html(20))?;
            assert_eq!(losses, 0, "{source}");
            let (source, losses, many) = import(&html(80))?;
            assert_eq!(losses, 0, "{source}");
            assert!(few < 60, "{few} read-back parses for {item:?}");
            assert!(many <= few + 12, "{few} parses, then {many} for {item:?}");
            for (closer, bare) in [("*", "{**}*}"), ("~", "{~~}~}"), ("/", "{//}/}")] {
                let asked = html(80).matches(&format!("{closer}}}")).count();
                let placed = format!("{{{closer}\\{closer}}}{closer}}}");
                assert_eq!(source.matches(&placed).count(), asked, "{item:?}");
                assert!(!source.contains(bare), "{item:?}");
            }
        }
    }
    Ok(())
}
