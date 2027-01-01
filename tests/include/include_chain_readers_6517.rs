//! Exports and diffs read a chain of includes as deep as its HTML shows it (C2-A-171).
use carve::api::{
    Carve, IncludeAnswer, ParseOptions, RenderOptions, Tree, extensions, parse, render_tree,
};
use carve::export::{self, ExportOptions};
use carve::include::{Cause, Includes, Request};
use carve::options::Profile;
use std::fmt::Write as _;
use std::sync::Arc;

const FILES: usize = 17;

/// `text` with `mark` in front of each line, `depth` times.
fn prefixed(mark: &str, depth: usize, text: &str) -> String {
    let marks = mark.repeat(depth);
    text.lines().fold(String::new(), |mut out, line| {
        let _ = writeln!(out, "{}", format!("{marks}{line}").trim_end());
        out
    })
}

/// `top` and [`FILES`] files of nested blocks, each made by `wrap`, with `last` in the innermost.
fn tree(top: &str, last: &str, wrap: impl Fn(&str) -> String) -> Tree {
    tree_with(ParseOptions::default(), top, last, wrap)
}

fn tree_with(
    mut options: ParseOptions,
    top: &str,
    last: &str,
    wrap: impl Fn(&str) -> String,
) -> Tree {
    let files: Vec<String> = (1..FILES)
        .map(|at| match at + 1 {
            FILES => wrap(last),
            next => wrap(&format!("{{{{ {next} }}}}")),
        })
        .collect();
    let source = format!("{top}\n\n{}", wrap("{{ 1 }}"));
    let resolver = move |request: &Request<'_>| {
        let at: usize = request.path.parse().map_err(|_| Cause::NotFound)?;
        let text = files.get(at - 1).ok_or(Cause::NotFound)?;
        Ok(IncludeAnswer::new(text.clone(), request.path.to_string()))
    };
    options.includes = Some(Includes::new(Arc::new(resolver)));
    parse(&source, &options).expect("a tree")
}

fn quoted(depth: usize) -> impl Fn(&str) -> String {
    move |text| prefixed("> ", depth, text)
}

/// Runs `test` with the stack that the owned copy of a deep tree takes in a debug build.
fn on_large_stack(test: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(1 << 27).spawn(test);
    if let Err(panic) = thread.expect("a thread").join() {
        std::panic::resume_unwind(panic);
    }
}

/// The diff of `old` and `new`, which has to hold `expected` as the render of `new` does.
fn assert_in_both(old: &Tree, new: &Tree, options: &RenderOptions, expected: &str) {
    assert_in_both_of(&Carve::new(), old, new, options, expected);
}

fn assert_in_both_of(
    host: &Carve,
    old: &Tree,
    new: &Tree,
    options: &RenderOptions,
    expected: &str,
) {
    let html = host.render_tree(new, options).expect("HTML");
    assert_eq!(html.matches(expected).count(), 1, "HTML: {expected}");
    let diff = host.render_diff(old, new, options).expect("a diff");
    assert_eq!(diff.matches(expected).count(), 1, "diff: {expected}");
}

#[test]
fn exports_resolve_a_heading_in_the_innermost_file() {
    on_large_stack(|| {
        let top = "See </#Target> and </#Target-2>.\n\n= Target";
        let tree = tree(top, "= Target", quoted(50));
        let html = render_tree(&tree, &RenderOptions::default()).expect("HTML");
        for link in [
            r##"<a href="#Target">Target</a>"##,
            r##"<a href="#Target-2">Target</a>"##,
        ] {
            assert_eq!(html.matches(link).count(), 1, "{link}");
        }
        let options = ExportOptions::default();
        for (name, exported) in [
            ("plain", export::to_plain_text(&tree, &options)),
            ("markdown", export::to_markdown(&tree, &options)),
            ("ansi", export::to_ansi(&tree, &options)),
        ] {
            let output = exported.expect(name).output;
            assert!(!output.contains("</#"), "{name}: {}", last_lines(&output));
        }
    });
}

fn last_lines(text: &str) -> String {
    let lines: Vec<_> = text.lines().rev().take(4).collect();
    lines.join("\n")
}

#[test]
fn a_diff_resolves_references_of_the_innermost_file() {
    on_large_stack(|| {
        let with = |last: &str, word: &str| {
            tree(&format!("{{#deep}}\n= Target\n\n{word}"), last, quoted(60))
        };
        for (last, expected) in [
            ("See </#deep>.", r##"See <a href="#deep">Target</a>."##),
            ("See [x][Target].", r##"See <a href="#deep">x</a>."##),
        ] {
            let (old, new) = (with(last, "old"), with(last, "new"));
            assert_in_both(&old, &new, &RenderOptions::default(), expected);
        }
    });
}

#[test]
fn a_diff_without_positions_numbers_a_caption_of_the_innermost_file() {
    on_large_stack(|| {
        let table = "| a |\n^ Table #: Same";
        let with = |word: &str| {
            let mut options = ParseOptions::default();
            options.positions = false;
            tree_with(options, &format!("{word}\n\n{table}"), table, quoted(60))
        };
        let (old, new) = (with("old"), with("new"));
        // A document transform reads the tree without the positions that the diff gives it.
        let mut transforming = Carve::new();
        let transform = extensions::heading_numbers(extensions::HeadingNumbersOptions::default());
        transforming.register(transform).expect("an extension");
        for host in [Carve::new(), transforming] {
            for expected in ["Table 1: Same", "Table 2: Same"] {
                assert_in_both_of(&host, &old, &new, &RenderOptions::default(), expected);
            }
        }
    });
}

#[test]
fn a_diff_under_a_profile_keeps_the_name_of_a_task_of_the_innermost_file() {
    on_large_stack(|| {
        // C2-H-032: the name reads the authored blocks, not their degraded form.
        let task = "- [ ] a `b`{=html}";
        let (old, new) = (tree("old", task, quoted(60)), tree("new", task, quoted(60)));
        let mut options = RenderOptions::default();
        options.profile = Profile::Article;
        assert_in_both(&old, &new, &options, r#"aria-label="a ""#);
    });
}
