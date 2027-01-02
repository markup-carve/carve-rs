//! carve-rs#6544: `lint --fix` changes nothing of a document but the findings it fixes (C2-T-049).
use crate::cli_stdin::WriteStdin;
use crate::common::parse_json;
use crate::temp_dir::TempDir;
use carve::api::{self, EncodeOptions, LintOptions, ParseOptions};
use serde_json::{Value, json};
use std::ops::Range;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const OPTIONS: &str = " {1} showLineNumbers";

fn fix(input: &str) -> (String, String) {
    fix_with(&[], input)
}

fn fix_with(flags: &[&str], input: &str) -> (String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["lint", "--fix"])
        .args(flags)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// The fixed text of each source, from one run per batch.
fn fix_all(name: &str, sources: &[String]) -> Vec<String> {
    let dir = TempDir::new(name);
    let root = dir.path();
    let names: Vec<String> = (0..sources.len()).map(|at| format!("{at}.crv")).collect();
    for (name, source) in names.iter().zip(sources) {
        std::fs::write(root.join(name), source).unwrap();
    }
    let batches: Vec<&[String]> = names.chunks(names.len().div_ceil(4).max(1)).collect();
    in_threads(&batches, |batch| {
        let output = Command::new(env!("CARGO_BIN_EXE_carve"))
            .args(["lint", "--fix", "--write"])
            .args(*batch)
            .current_dir(root)
            .output()
            .unwrap();
        assert_ne!(output.status.code(), Some(2), "{output:?}");
    });
    let read = |name: &String| std::fs::read_to_string(root.join(name)).unwrap();
    names.iter().map(read).collect()
}

fn in_threads<T: Sync, R: Send>(items: &[T], run: impl Fn(&T) -> R + Sync) -> Vec<R> {
    std::thread::scope(|scope| {
        let run = &run;
        let parts = items.chunks(items.len().div_ceil(4).max(1));
        let parts: Vec<_> = parts
            .map(|part| scope.spawn(move || part.iter().map(run).collect::<Vec<R>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap())
            .collect()
    })
}

fn corpus() -> Vec<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("spec-conformance");
    let cases = std::fs::read_dir(root.join("clause-cases")).unwrap();
    let mut files: Vec<PathBuf> = cases.map(|entry| entry.unwrap().path()).collect();
    files.push(root.join("examples.json"));
    let mut sources = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(file).unwrap();
        let data = parse_json(&text);
        let list = data["cases"].as_array().or(data["examples"].as_array());
        for case in list.into_iter().flatten() {
            let texts = [&case["input"], &case["stdin"], &case["expected"]["carve"]];
            sources.extend(
                texts
                    .iter()
                    .filter_map(|text| text.as_str().map(String::from)),
            );
        }
    }
    sources.sort();
    sources.dedup();
    assert!(sources.len() > 3000, "{}", sources.len());
    sources
}

fn tree(source: &str, positions: bool) -> Option<Value> {
    let tree = api::parse(source, &ParseOptions::default()).ok()?;
    let mut options = EncodeOptions::default();
    options.positions = positions;
    let mut tree = parse_json(&api::encode_tree_with(&tree, options));
    tree.as_object_mut()?.remove("srcByteLength");
    Some(tree)
}

fn code_blocks(node: &mut Value, visit: &mut impl FnMut(&mut Value)) {
    if node["type"] == "code_block" {
        visit(node);
    }
    match node {
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|value| code_blocks(value, visit)),
        Value::Array(items) => items.iter_mut().for_each(|item| code_blocks(item, visit)),
        _ => {}
    }
}

/// The source with line options behind each code fence that names a language, or `None` where they change the tree.
fn with_options(source: &str) -> Option<String> {
    let mut ends = Vec::new();
    code_blocks(&mut tree(source, true)?, &mut |code| {
        let Some(start) = code["pos"]["startOffset"].as_u64() else {
            return;
        };
        let mut at = usize::try_from(start).unwrap();
        for line in source[at..].split_inclusive('\n') {
            let own = line.trim_start_matches([' ', '\t', '>']);
            if own.starts_with("```") {
                if code.get("syntax").is_some() && code["pos"].get("file").is_none() {
                    ends.push(at + line.trim_end().len());
                }
                break;
            }
            at += line.len();
        }
    });
    ends.sort_unstable();
    let mut written = source.to_string();
    for end in ends.iter().rev() {
        written.insert_str(*end, OPTIONS);
    }
    (!ends.is_empty() && tree(&written, false)? == tree(source, false)?).then_some(written)
}

/// The tree of the source with the attributes of `OPTIONS` on each code block that names a language.
fn highlighted(source: &str) -> Value {
    let mut tree = tree(source, false).unwrap();
    code_blocks(&mut tree, &mut |code| {
        if code.get("syntax").is_none() {
            return;
        }
        let attrs = code
            .as_object_mut()
            .unwrap()
            .entry("attrs")
            .or_insert(json!({}));
        let attrs = attrs.as_object_mut().unwrap();
        let classes = attrs.entry("classes").or_insert(json!([]));
        let classes = classes.as_array_mut().unwrap();
        if !classes.contains(&json!("line-numbers")) {
            classes.push(json!("line-numbers"));
        }
        let keys = attrs.entry("keyValues").or_insert(json!([]));
        let keys = keys.as_array_mut().unwrap();
        let named = |pair: &Value| {
            pair[0]
                .as_str()
                .unwrap()
                .eq_ignore_ascii_case("data-highlight")
        };
        if !keys.iter().any(named) {
            keys.push(json!(["data-highlight", "1"]));
        }
    });
    tree
}

/// The findings that `lint --fix` may fix, and whether one of them rewrites references in other blocks.
fn fixable(source: &str) -> (Vec<(String, Range<usize>)>, bool) {
    let found = api::lint(source, &LintOptions::default())
        .unwrap()
        .diagnostics;
    let rules = include_str!("../../spec-data/lint-rules.json");
    let rules = parse_json(rules);
    let fixes = |code: &str| {
        let mut rows = rules["rules"].as_array().unwrap().iter();
        rows.any(|row| row["id"] == code && row.get("fix").is_some())
    };
    let elsewhere = found
        .iter()
        .any(|entry| entry.code.as_str() == "snippet-in-heading-id");
    let ranges = found
        .iter()
        .filter(|entry| fixes(entry.code.as_str()))
        .filter_map(|entry| Some((entry.code.as_str().to_string(), entry.range?)))
        .map(|(code, range)| (code, range.start_offset..range.end_offset));
    (ranges.collect(), elsewhere)
}

#[test]
fn a_fixed_corpus_document_keeps_every_block_without_a_finding() {
    let sources = corpus();
    let fixed = fix_all("fix-corpus-6544", &sources);
    let mut changed = 0;
    for (source, fixed) in sources.iter().zip(&fixed) {
        if source == fixed {
            continue;
        }
        changed += 1;
        let placed = tree(source, true).unwrap();
        let (before, after) = (tree(source, false).unwrap(), tree(fixed, false).unwrap());
        let [placed, before, after] =
            [&placed, &before, &after].map(|tree| tree["children"].as_array().unwrap());
        assert_eq!(before.len(), after.len(), "{source:?}\n{fixed:?}");
        let (findings, elsewhere) = fixable(source);
        for ((place, before), after) in placed.iter().zip(before).zip(after) {
            let offset = |name: &str| {
                let offset = place["pos"][name].as_u64().unwrap_or(0);
                usize::try_from(offset).unwrap()
            };
            let own = offset("startOffset")..offset("endOffset");
            let meets = |found: &Range<usize>| found.start < own.end && own.start < found.end;
            let met: Vec<_> = findings.iter().filter(|(_, range)| meets(range)).collect();
            if met
                .iter()
                .any(|(code, _)| code == "thematic-break-spelling")
            {
                assert_eq!(before["type"], "paragraph", "{source:?}");
                assert_eq!(after["type"], "thematic_break", "{source:?}");
            } else if elsewhere || !met.is_empty() {
                assert_eq!(before["type"], after["type"], "{source:?}\n{fixed:?}");
            } else {
                assert_eq!(before, after, "{source:?}\n{fixed:?}");
            }
        }
    }
    assert!(changed > 40, "{changed}");
}

fn options_move_to_their_code_block(name: &str, sources: impl Iterator<Item = String>) -> usize {
    let sources: Vec<String> = sources.collect();
    let (plain, written): (Vec<String>, Vec<String>) = in_threads(&sources, |source| {
        // A fix of another finding is the subject of the test above.
        let written = with_options(source).filter(|_| fixable(source).0.is_empty());
        written.map(|written| (source.clone(), written))
    })
    .into_iter()
    .flatten()
    .unzip();
    let fixed = fix_all(name, &written);
    let rows: Vec<_> = plain.iter().zip(&written).zip(&fixed).collect();
    let moved = in_threads(&rows, |((source, written), fixed)| {
        // A fence line with more words than the options has no fix.
        if written == fixed {
            let found = api::lint(written.as_str(), &LintOptions::default()).unwrap();
            let fixable = |entry: &api::Entry| entry.message.contains("Run lint --fix");
            assert!(!found.diagnostics.iter().any(fixable), "{written:?}");
            return false;
        }
        assert_eq!(
            tree(fixed, false).unwrap(),
            highlighted(source),
            "{written:?}\n{fixed:?}"
        );
        true
    });
    moved.into_iter().filter(|moved| *moved).count()
}

#[test]
fn line_options_in_the_corpus_move_to_their_code_block() {
    let moved = options_move_to_their_code_block("fence-corpus-6544", corpus().into_iter());
    assert!(moved > 90, "{moved}");
}

#[test]
fn line_options_move_to_their_code_block_in_every_container() {
    // The start of the first line, and that of the lines below it.
    let containers = [
        ("", ""),
        ("  ", "  "),
        ("> ", "> "),
        ("> > ", "> > "),
        ("- ", "  "),
        ("-   ", "    "),
        ("-\t", "\t"),
        ("-{.code} ", "         "),
        ("-{title=\"a > b\"} ", "                 "),
        ("- [ ] ", "      "),
        ("- [x] ", "      "),
        ("- [!] ", "      "),
        ("-{.c} [-] ", "          "),
        ("1. ", "   "),
        ("(iv) ", "     "),
        (". ", "  "),
        (".{.c} [ ] ", "          "),
        ("> - [x] ", ">       "),
        ("- [ ] > ", "      > "),
        ("> -{.a} > ", ">       > "),
        ("- [ ] - [!] ", "            "),
        ("[^n]: ", "      "),
        (":: t\n:{.d} ", "      "),
        ("> ::: note\n> ", "> "),
        ("- a\n-{.c} ", "      "),
        ("- a\n+\n", ""),
    ];
    let above = [
        "",
        "text\n",
        "== Guide\n",
        "[x]: /u\n",
        "*[AB]: abc\n",
        "[^m]: note\n",
        "![a](b)\n",
        "![a](b)\n^ cap\n",
        "%% c\n",
        "> q\n",
        "- i\n",
        ":: t\n",
        "| a |\n",
        "***\n",
        "```\nx\n```\n",
        "::: note\nx\n:::\n",
        "text\n{.x}\n",
        "{.x}\n",
        "{#i}\n%% {c}\n",
        "{data-highlight=3}\n",
    ];
    let fences = ["```js", "```js \"a \\\" b\" [l]"];
    let mut sources = Vec::new();
    for (first, below) in containers {
        for above in above {
            for fence in fences {
                let body = format!("{above}{fence}\nrun()\n```\n");
                let lines = body.strip_suffix('\n').unwrap();
                let lines = lines.replace('\n', &format!("\n{below}"));
                let source = format!("AB [x][] [^n] [^m]\n\n{first}{lines}\n\nend\n");
                sources.push(source);
            }
            let source: &String = &sources[sources.len() - 2];
            sources.push(source.replace('\n', "\r\n"));
        }
    }
    let count = sources.len();
    let moved = options_move_to_their_code_block("fence-containers-6544", sources.into_iter());
    assert!(count > 1500 && moved * 10 > count * 9, "{moved} of {count}");
}

#[test]
fn the_reported_documents() {
    for (input, expected) in [
        (
            "== Guide\n  ```js {1}\n  run()\n  ```\n",
            "== Guide\n\n  {data-highlight=1}\n  ```js\n  run()\n  ```\n",
        ),
        (
            "> [x]: /u\n> ```js {1}\n> run()\n> ```\n",
            "> [x]: /u\n>\n> {data-highlight=1}\n> ```js\n> run()\n> ```\n",
        ),
        // Nothing above takes the attribute line.
        (
            "> ::: note\n> ```js {1}\n> run()\n> ```\n> :::\n",
            "> ::: note\n> {data-highlight=1}\n> ```js\n> run()\n> ```\n> :::\n",
        ),
        (
            "-{.code} ```js {1}\n         run()\n         ```\n",
            "-{.code} {data-highlight=1}\n         ```js\n         run()\n         ```\n",
        ),
        (
            "- [!] ```js {1}\n      run()\n      ```\n",
            "- [!] {data-highlight=1}\n      ```js\n      run()\n      ```\n",
        ),
        (
            "- a\n+\n```js {1}\nrun()\n```\n",
            "- a\n+\n{data-highlight=1}\n```js\nrun()\n```\n",
        ),
        (
            "-{title=\"a\tb\"} ```js {1}\n                run()\n                ```\n",
            "-{title=\"a\tb\"} {data-highlight=1}\n                ```js\n                run()\n                ```\n",
        ),
        (
            "-{title=\"a\u{FEFF}b\"} ```js {1}\n               run()\n               ```\n",
            "-{title=\"a\u{FEFF}b\"} {data-highlight=1}\n               ```js\n               run()\n               ```\n",
        ),
        // A no-break space is text.
        (
            "\u{A0}\n```js {1}\nrun()\n```\n",
            "\u{A0}\n\n{data-highlight=1}\n```js\nrun()\n```\n",
        ),
        (
            "\u{FEFF}> ```js {1}\n> run()\n> ```\n",
            "\u{FEFF}> {data-highlight=1}\n> ```js\n> run()\n> ```\n",
        ),
    ] {
        let (fixed, report) = fix(input);
        assert_eq!(fixed, expected);
        let (summary, left) = report.split_once('\n').unwrap();
        assert_eq!(summary, "<stdin>: fixed fence-title-syntax 1");
        assert!(!left.contains("fence-title-syntax"), "{left}");
    }
}

#[test]
fn fences_without_a_fix_do_not_hold_back_the_others() {
    // An attribute line turns into text here, and a blank line ends the attachment.
    let attached = "- +\n```js {1}\nx\n```\n\n***\n\n";
    let free = "```js {1}\nx\n```\n\n";
    let moved = "{data-highlight=1}\n```js\nx\n```\n\n";
    for (many, others) in [(1, 1), (10, 20), (60, 40)] {
        let held = attached.repeat(many);
        let (fixed, _) = fix(&format!("{held}{}", free.repeat(others)));
        assert_eq!(fixed, format!("{held}{}", moved.repeat(others)));
        let mixed = free.to_string() + attached;
        let expected = moved.to_string() + attached;
        assert_eq!(fix(&mixed.repeat(many)).0, expected.repeat(many));
    }
}

#[test]
fn a_fence_without_a_fix_does_not_hold_back_those_behind_it() {
    let held = "- +\n```js {1}\nx\n```\n";
    let behind = "\n  ```js {1}\n  x\n  ```\n";
    let moved = "\n  {data-highlight=1}\n  ```js\n  x\n  ```\n";
    for count in [1, 2, 40] {
        let (fixed, _) = fix(&format!("{held}{}", behind.repeat(count)));
        assert_eq!(fixed, format!("{held}{}", moved.repeat(count)));
    }
    let item = format!("{held}{behind}\n***\n\n");
    let expected = format!("{held}{moved}\n***\n\n");
    assert_eq!(fix(&item.repeat(30)).0, expected.repeat(30));

    // The attribute line would open a fence here that runs on into the blocks below.
    let open = format!("{held}  text\n- ```js\n  x\n  ```\n\n***\n\n");
    let free = "```js {1}\nx\n```\n\n";
    let free_moved = "{data-highlight=1}\n```js\nx\n```\n\n";
    for count in [1, 5] {
        let (fixed, _) = fix(&format!("{open}{}", free.repeat(count)));
        assert_eq!(fixed, format!("{open}{}", free_moved.repeat(count)));
    }
}

#[test]
fn a_last_fence_without_a_fix_does_not_hold_back_those_in_front_of_it() {
    let held = "- +\n```js \"a \\\" b\" {1}\nx\n```\n";
    let open = "- +\n```js {1}\nx\n```\n  text\n- ```js\n  x\n  ```\n\n***\n\n";
    let free = "```js {1}\nx\n```\n\n";
    let free_moved = "{data-highlight=1}\n```js\nx\n```\n\n";
    let defined = "> [x]: /u\n> ```js {1}\n> x\n> ```\n\n";
    let defined_moved = "> [x]: /u\n>\n> {data-highlight=1}\n> ```js\n> x\n> ```\n\n";
    for (between, moved) in [
        (free.to_string(), free_moved.to_string()),
        (free.repeat(5), free_moved.repeat(5)),
        (defined.to_string(), defined_moved.to_string()),
    ] {
        for count in [0, 1, 30] {
            let held = format!("{held}\n***\n\n").repeat(count);
            let (fixed, _) = fix(&format!("{open}{between}{held}"));
            assert_eq!(fixed, format!("{open}{moved}{held}"));
        }
        for count in [5, 8, 20] {
            let behind = open.repeat(count);
            let (fixed, _) = fix(&format!("{open}{between}{behind}"));
            assert_eq!(fixed, format!("{open}{moved}{behind}"));
            let (fixed, _) = fix(&format!("{behind}{between}"));
            assert_eq!(fixed, format!("{behind}{moved}"));
            let mixed = format!("{open}{between}").repeat(count);
            assert_eq!(fix(&mixed).0, format!("{open}{moved}").repeat(count));
        }
    }
}

#[test]
fn a_fence_behind_one_without_a_fix_is_checked_in_its_own_blocks() {
    let open = "- +\n```js {1}\nx\n```\n  text\n- ```js\n  x\n  ```\n\n";
    let fence = "```js {1}\nx\n```\n";
    let moved = "{data-highlight=1}\n```js\nx\n```\n";
    for (above, below) in [
        ("---\n", "text\n\n---\n"),
        ("::: note\n```js\ny\n```\n\n", ":::\n"),
        ("> q\n\n", ""),
    ] {
        let blank = if above.ends_with("\n\n") { "" } else { "\n" };
        for count in [1, 6] {
            let source = format!("{open}{above}{fence}{below}\n").repeat(count);
            let expected = format!("{open}{above}{blank}{moved}{below}\n").repeat(count);
            assert_eq!(fix(&source).0, expected);
            let crlf = source.replace('\n', "\r\n");
            assert_eq!(fix(&crlf).0, expected.replace('\n', "\r\n"));
        }
    }
}

#[test]
fn options_move_in_the_body_of_an_extension() {
    let flags = [
        "--extensions",
        r#"["carve.details","carve.spoiler","carve.tabs"]"#,
    ];
    let fence = "```js {1}\nx\n```\n";
    let moved = "{data-highlight=1}\n```js\nx\n```\n";
    for (open, close) in [
        ("::: details \"T\"\n", ":::\n"),
        ("::: spoiler\n", ":::\n"),
        ("::: spoiler\ntext\n\n%% c\n\n", "\n:::\n"),
        (":::: details\n::: spoiler\n", ":::\n::::\n"),
        ("::::: tabs\n:::: tab \"A\"\n", "::::\n:::::\n"),
    ] {
        let (fixed, _) = fix_with(&flags, &format!("{open}{fence}{close}"));
        let blank = if open.ends_with("\n\n") { "" } else { "\n" };
        assert_eq!(fixed, format!("{open}{blank}{moved}{close}"));
    }
}
