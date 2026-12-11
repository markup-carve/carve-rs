//! Port of carve-php 0.1.18 `tests/TestCase/Lint/PlatformAutolinkLintTest.php`, `testBattery` and
//! `testReadingsThatMatchTheReferenceEngine`, as carve-js ported it (carve#7084, #7085, #7086).
//! Its `tilde fence` row is left out: `~~~` opens no code block in 0.2.

use carve::lint::{LintOptions, lint};

const M: &str = "platform-mention-token";
const I: &str = "platform-issue-reference";

type Found = (&'static str, usize, usize, String);

fn summarize(source: &str, rules: &[(&str, &str)]) -> Vec<Found> {
    let mut options = {
        let mut value = LintOptions::default();
        value.platforms = vec![carve::api::Platform::Github];
        value
    };
    for (rule, level) in rules {
        options.rules.insert(
            (*rule).into(),
            level.parse::<carve::api::RuleSetting>().ok().unwrap(),
        );
    }
    let starts: Vec<usize> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    lint(source, &options)
        .into_iter()
        .filter(|d| d.code.starts_with("platform-"))
        .map(|d| {
            let pos = d.pos.expect("a platform finding has a position");
            let (start, end) = (pos.start_offset as usize, pos.end_offset as usize);
            let line = starts.iter().rposition(|&at| at <= start).unwrap_or(0);
            let code = if d.code == M { M } else { I };
            (
                code,
                line + 1,
                start - starts[line] + 1,
                source[start..end].to_owned(),
            )
        })
        .collect()
}

fn expect(found: &[(&'static str, usize, usize, &str)]) -> Vec<Found> {
    found
        .iter()
        .map(|&(code, line, column, text)| (code, line, column, text.to_owned()))
        .collect()
}

type Row = (
    &'static str,
    &'static str,
    &'static [(&'static str, usize, usize, &'static str)],
);

const ROWS: &[Row] = &[
    ("email prose", "Write to user@example.com today.\n", &[]),
    (
        "types package",
        "Install @types/node now.\n",
        &[(M, 1, 9, "@types")],
    ),
    (
        "param annotation",
        "The @param annotation.\n",
        &[(M, 1, 5, "@param")],
    ),
    (
        "daily shortcut",
        "The @daily shortcut.\n",
        &[(M, 1, 5, "@daily")],
    ),
    ("issue number", "See #42 now.\n", &[(I, 1, 5, "#42")]),
    ("issue in parens", "See (#123) now.\n", &[(I, 1, 6, "#123")]),
    ("selector", "The #a1 selector.\n", &[]),
    ("release tag", "The #release-1.0 tag.\n", &[]),
    ("markdown heading", "## 2 things\n", &[]),
    (
        "inline code is scanned",
        "Use `@param` and `#42` here.\n",
        &[(M, 1, 6, "@param"), (I, 1, 19, "#42")],
    ),
    ("plain code fence", "```\n@param and #42\n```\n", &[]),
    ("raw code fence", "```=html\n@param and #42\n```\n", &[]),
    (
        "frontmatter",
        "---\nauthor: @mark\nissue: #42\n---\n\nBody.\n",
        &[],
    ),
    (
        "link reference definition",
        "[a]: https://e.com/@mark/#42\n\nSee [a].\n",
        &[],
    ),
    (
        "abbreviation definition",
        "*[HTML]: @mark and #42\n\nHTML here.\n",
        &[],
    ),
    (
        "link destination",
        "See [x](https://e.com/@mark/#42) now.\n",
        &[],
    ),
    ("bare url", "See https://e.com/#99 now.\n", &[]),
    (
        "link label",
        "See [@param](https://e.com) now.\n",
        &[(M, 1, 6, "@param")],
    ),
    (
        "bare close-paren text",
        "See ](#123) now.\n",
        &[(I, 1, 7, "#123")],
    ),
    ("line comment", "%% @param and #42\n\nBody.\n", &[]),
    (
        "both tokens",
        "Both @param and #42 here.\n",
        &[(M, 1, 6, "@param"), (I, 1, 17, "#42")],
    ),
    ("double at", "Email a@@b now.\n", &[]),
    ("path segment", "Path a/#42 here.\n", &[]),
    ("double hash", "Tag ##42 here.\n", &[]),
    (
        "dotted mention",
        "The @a.b.c name.\n",
        &[(M, 1, 5, "@a.b.c")],
    ),
    (
        "mention before period",
        "End with @mark.\n",
        &[(M, 1, 10, "@mark")],
    ),
    ("issue with suffix", "See #42-x now.\n", &[]),
    ("underscore mention", "The @_x tag.\n", &[(M, 1, 5, "@_x")]),
    ("digit mention", "The @1x tag.\n", &[(M, 1, 5, "@1x")]),
    (
        "unreferenced footnote",
        "Body.\n\n[^n]: About @param and #42\n",
        &[],
    ),
    (
        "referenced footnote",
        "Body[^n] text.\n\n[^n]: About @param and #42\n",
        &[(M, 3, 13, "@param"), (I, 3, 24, "#42")],
    ),
    (
        "caption before fence",
        "^ Caption with @param and #42\n\n```\ncode\n```\n",
        &[(M, 1, 16, "@param"), (I, 1, 27, "#42")],
    ),
    (
        "caption after fence",
        "```\ncode\n```\n\n^ Caption with @param and #42\n",
        &[(M, 5, 16, "@param"), (I, 5, 27, "#42")],
    ),
    ("quoted fence", "> ```\n> @param and #42\n> ```\n", &[]),
    ("list fence", "- ```\n  @param and #42\n  ```\n", &[]),
    (
        "heading content",
        "# About @param and #42\n",
        &[(M, 1, 9, "@param"), (I, 1, 20, "#42")],
    ),
    (
        "table cells",
        "| a | b |\n|---|---|\n| @param | #42 |\n",
        &[(M, 3, 3, "@param"), (I, 3, 12, "#42")],
    ),
    ("email autolink", "Mail <mark@example.com> now.\n", &[]),
    ("url autolink", "See <https://e.com/#99> now.\n", &[]),
    (
        "escaped mention",
        "Use \\@param here.\n",
        &[(M, 1, 6, "@param")],
    ),
    ("escaped issue", "Use \\#42 here.\n", &[(I, 1, 6, "#42")]),
    (
        "unreferenced footnote continuation",
        "Body.\n\n[^n]: First @param line\n    second #42 line\n",
        &[],
    ),
    (
        "referenced footnote continuation",
        "Body[^n].\n\n[^n]: First @param line\n    second #42 line\n",
        &[(M, 3, 13, "@param"), (I, 4, 12, "#42")],
    ),
    (
        "different referenced footnote",
        "Body[^m].\n\n[^n]: About @param\n\n[^m]: ok\n",
        &[],
    ),
    (
        "indented link reference definition",
        "  [a]: https://e.com/@mark\n\nSee [a].\n",
        &[],
    ),
    ("comment fence", "%%%\n@param and #42\n%%%\n\nBody.\n", &[]),
    (
        "after frontmatter",
        "---\ntitle: x\n---\n\nSee @param now.\n",
        &[(M, 5, 5, "@param")],
    ),
    (
        "late thematic break",
        "Body.\n\n---\nauthor: @mark\n---\n",
        &[(M, 4, 9, "@mark")],
    ),
    ("unclosed fence", "```\n@param and #42\n", &[]),
    ("fence with language", "``` php\n@param\n```\n", &[]),
    (
        "div is scanned",
        "::: note\n@param and #42\n:::\n",
        &[(M, 2, 1, "@param"), (I, 2, 12, "#42")],
    ),
    ("mention starts", "@param starts.\n", &[(M, 1, 1, "@param")]),
    ("issue starts", "#42 starts.\n", &[(I, 1, 1, "#42")]),
    (
        "bare URL query holds an at-word",
        "See https://e.com/x?u=@mark now.\n",
        &[],
    ),
    (
        "bare URL query holds a hash-number",
        "See https://e.com/x?a=1&b=#42 now.\n",
        &[],
    ),
    (
        "bare URL path holds an at-word after a colon",
        "See https://e.com/x:@mark now.\n",
        &[],
    ),
    (
        "link destination query holds an at-word",
        "See [x](https://e.com/y?u=@mark) now.\n",
        &[],
    ),
    (
        "relative destination holds an at-word",
        "See [x](/y?u=@mark) now.\n",
        &[],
    ),
    (
        "relative destination holds a hash-number",
        "See [x](/y?a=1&b=#42) now.\n",
        &[],
    ),
    (
        "a destination inside a code span is masked",
        "Use `[x](#42)` here.\n",
        &[],
    ),
    (
        "an abbreviation definition in a blockquote is read",
        "> *[HTML]: @mark\n",
        &[(M, 1, 12, "@mark")],
    ),
    (
        "an abbreviation definition at column 0 is not",
        "*[HTML]: @mark\n",
        &[],
    ),
];

#[test]
fn c2_w_109_battery() {
    let failed: Vec<String> = ROWS
        .iter()
        .filter_map(|&(name, source, expected)| {
            let found = summarize(source, &[]);
            (found != expect(expected)).then(|| format!("{name}: {found:?}"))
        })
        .collect();
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn c2_w_109_a_token_is_read_across_the_nodes_the_parse_split_it_into() {
    assert_eq!(summarize("A b@@c, x/#1, ##2 and #3-x.\n", &[]), vec![]);
    assert_eq!(
        summarize("See *@a*.b and `#4`.\n", &[]),
        expect(&[(M, 1, 6, "@a"), (I, 1, 17, "#4")])
    );
    assert_eq!(
        summarize("Go https://e.com/@a?b=#5 then @c and #6.\n", &[]),
        expect(&[(M, 1, 31, "@c"), (I, 1, 38, "#6")])
    );
    assert_eq!(
        summarize("#7/ #8# #9_ @d.e. @f-\n", &[]),
        expect(&[(M, 1, 13, "@d.e"), (M, 1, 19, "@f-")])
    );
}

#[test]
fn c2_w_109_each_rule_switches_off_by_itself() {
    let codes = |rule: &str| -> Vec<&str> {
        summarize("`@a` and `#1`\n", &[(rule, "off")])
            .into_iter()
            .map(|found| found.0)
            .collect()
    };
    assert_eq!(codes(M), vec![I]);
    assert_eq!(codes(I), vec![M]);
}
