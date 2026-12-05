use carve::lint::{LintOptions, lint};
use carve::options::HeadingIds;

fn fix(source: &str, options: &LintOptions, settings: Option<&LintOptions>) -> Option<String> {
    let reported = lint(source, options)
        .into_iter()
        .filter(|entry| entry.code == "snippet-in-heading-id")
        .filter_map(|entry| usize::try_from(entry.pos?.start_offset).ok())
        .collect();
    carve::lint::fix_heading_ids(source, settings, &reported).map(|(output, _)| output)
}

fn fixed(source: &str) -> String {
    let options = LintOptions::default();
    fix(source, &options, Some(&options)).unwrap_or_else(|| source.to_string())
}

#[test]
fn snippet_in_heading_id_clause_cases() {
    let definition = "{$v}: 2.4.0\n\n";
    let cases = [
        (
            "CC-3024",
            "= Upgrade {{ $v }}\n",
            HeadingIds::KeepCase,
            true,
        ),
        (
            "CC-3025",
            "{#upgrade}\n= Upgrade {{ $v }}\n",
            HeadingIds::KeepCase,
            false,
        ),
        (
            "CC-3026",
            "= A *{{ $v }}* and {{ $v }}\n",
            HeadingIds::KeepCase,
            true,
        ),
        (
            "CC-3027",
            "= Upgrade^[from {{ $v }}]\n",
            HeadingIds::KeepCase,
            false,
        ),
        ("CC-3028", "= Upgrade {{ $v }}\n", HeadingIds::Off, false),
        (
            "CC-3029",
            "= Upgrade :index[{{ $v }}]\n",
            HeadingIds::KeepCase,
            false,
        ),
    ];
    for (case, heading, mode, wanted) in cases {
        let source = format!("{definition}{heading}");
        let mut options = LintOptions::default();
        options.heading_ids = mode;
        let found: Vec<_> = lint(&source, &options)
            .into_iter()
            .filter(|d| d.code == "snippet-in-heading-id")
            .collect();
        assert_eq!(found.len(), usize::from(wanted), "{case}");
        if wanted {
            let start = source.find("{{").unwrap();
            let range = found[0].pos.as_ref().unwrap();
            assert_eq!(range.start(), start, "{case}");
            assert_eq!(range.end(), start + "{{ $v }}".len(), "{case}");
            assert_eq!(
                found[0].message,
                "The id of this heading comes from text with the snippet \"$v\", so it changes when the snippet does. Put an id line such as {#my-id} above the heading."
            );
        }
    }
}

#[test]
fn snippet_in_heading_id_ranges_and_paths() {
    let source = "Grüße ✓\n\n{$v}: 1\n\n= Größe {{ $v }}\n";
    let found = lint(source, &LintOptions::default())
        .into_iter()
        .find(|d| d.code == "snippet-in-heading-id")
        .unwrap();
    let range = found.pos.unwrap();
    assert_eq!(&source[range.start()..range.end()], "{{ $v }}");
    let source = "{$v}: 1\n\n> = Quote {{ $v }}\n\n- = List {{ $v }}\n\n::: note\n= Div {{ $v }}\n:::\n\n[^n]: = Note {{ $v }}\n";
    let paths: Vec<_> = lint(source, &LintOptions::default())
        .into_iter()
        .filter(|d| d.code == "snippet-in-heading-id")
        .map(|d| d.path.unwrap())
        .collect();
    assert_eq!(
        paths,
        [
            "/children/1/children/0",
            "/children/2/children/0/children/0",
            "/children/3/children/0",
            "/children/4/children/0"
        ]
    );
}

#[test]
fn snippet_heading_fix_updates_references() {
    let source = "{$v}: 2.4\n\n= Upgrade to Orbit {{ $v }}\n\n[go](#Upgrade-to-Orbit-2-4) and </#Upgrade-to-Orbit-2-4>\n";
    let output = "{$v}: 2.4\n\n{#Upgrade-to-Orbit}\n= Upgrade to Orbit {{ $v }}\n\n[go](#Upgrade-to-Orbit) and </#Upgrade-to-Orbit>\n";
    assert_eq!(fixed(source), output);
    assert_eq!(fixed(output), output);
    let definition = "{$v}: 2.4\n\n";
    assert_eq!(
        fixed(&(definition.to_string() + "> = H {{ $v }}\n")),
        definition.to_string() + "> {#H}\n> = H {{ $v }}\n"
    );
    assert_eq!(
        fixed(&(definition.to_string() + "- = H {{ $v }}\n")),
        definition.to_string() + "- {#H}\n  = H {{ $v }}\n"
    );
    assert_eq!(
        fixed(&(definition.to_string() + "# H {{ $v }}\n")),
        definition.to_string() + "{#H}\n# H {{ $v }}\n"
    );
    let source = "{$v}: 2.4\n\n= H {{ $v }}\n\n[go][target]\n\n[target]: #H-2-4\n";
    assert_eq!(
        fixed(source),
        "{$v}: 2.4\n\n{#H}\n= H {{ $v }}\n\n[go][target]\n\n[target]: #H\n"
    );
}

#[test]
fn snippet_heading_fix_refusals_and_layout() {
    let definition = "{$v}: 2.4\n\n";
    for source in [
        format!("{definition}{{#H}}\n= Other\n\n= H {{{{ $v }}}}\n"),
        format!("{definition}= H\n\n= H {{{{ $v }}}}\n"),
        format!("{definition}= {{{{ $v }}}}\n"),
        "{$v}: 2.4.0\n\n= A {{ $v }}\n\n= A 2.4.0\n\nSee </#A-2-4-0-2>.\n".to_string(),
        "{$v}: 2.4\n\n= H {{ $v }}\n\n```=html\n<a href=\"#H-2-4\">x</a>\n```\n".to_string(),
        "{$v}: 2.4\n\n= H {{ $v }}\n\n```=html\n<a href=\"#H-2-4:~:text=foo\">x</a>\n```\n"
            .to_string(),
        "{$v}: 2.4\n\n= H {{ $v }}\n\n```=html\n<p id=\"H\">x</p>\n```\n".to_string(),
        "{$v}: 2.4\n\n= H {{ $v }}\n\n```=html\n<p aria-labelledby=\"a H-2-4\">x</p>\n```\n"
            .to_string(),
        "{$v}: 2.4\n\n= H {{ $v }}\n\n[x#H-2-4]: #H%2D2%2D4\n".to_string(),
        "{$v}: 2.4.0\n\n= Größe {{ $v }}\n\n[x](#Gr%C3%B6%C3%9Fe-2-4-0)\n".to_string(),
    ] {
        assert_eq!(fixed(&source), source);
    }
    let definition = "Über {{ $v }}\n\n{$v}: 2.4.0\n\n";
    for (heading, expected) in [
        ("= Größe {{ $v }}\n", "{id=\"Größe\"}\n= Größe {{ $v }}\n"),
        ("- > = B {{ $v }}\n", "- > {#B}\n  > = B {{ $v }}\n"),
        (
            "1. x\n\n   = C {{ $v }}\n",
            "1. x\n\n   {#C}\n   = C {{ $v }}\n",
        ),
        (
            ": t\n\n- [ ] = D {{ $v }}\n",
            ": t\n\n- [ ] {#D}\n      = D {{ $v }}\n",
        ),
    ] {
        assert_eq!(
            fixed(&(definition.to_string() + heading)),
            definition.to_string() + expected
        );
    }
    assert_eq!(
        fixed("{$v}: 2.4\r\n\r\n= H {{ $v }}\r\n"),
        "{$v}: 2.4\r\n\r\n{#H}\r\n= H {{ $v }}\r\n"
    );
    let source = "{$v}: 2.4\n\n= Upgrade {{ $v }}\n\n[x](#upgrade-2-4)\n";
    let mut options = LintOptions::default();
    options.heading_ids = HeadingIds::Lower;
    assert!(fix(source, &options, None).is_none());
    assert_eq!(
        fix(source, &options, Some(&options)).unwrap(),
        "{$v}: 2.4\n\n{#upgrade}\n= Upgrade {{ $v }}\n\n[x](#upgrade)\n"
    );
    let source = "{$v}: 2.4\n\n{.x}\n= H {{ $v }}\n";
    assert_eq!(fixed(source), "{$v}: 2.4\n\n{.x}\n{#H}\n= H {{ $v }}\n");
}

#[test]
fn snippet_heading_five_slot_and_id_regressions() {
    let cases = [
        (
            "fnorder",
            3,
            "{$v}: 2.4.0\n\n= A {{ $v }}\n\nx[^n]\n\n[^n]: t\n\n    = Note {{ $v }}\n\n= B {{ $v }}\n\n</#Note-2-4-0> </#B-2-4-0>\n",
            "{$v}: 2.4.0\n\n{#A}\n= A {{ $v }}\n\nx[^n]\n\n[^n]: t\n\n    {#Note}\n    = Note {{ $v }}\n\n{#B}\n= B {{ $v }}\n\n</#Note> </#B>\n",
        ),
        (
            "unused",
            2,
            "{$v}: 2.4.0\n\n= A {{ $v }}\n\nx[^n]\n\n[^m]: unused\n\n    = U {{ $v }}\n\n[^n]: ok </#A-2-4-0>\n",
            "{$v}: 2.4.0\n\n{#A}\n= A {{ $v }}\n\nx[^n]\n\n[^m]: unused\n\n    = U {{ $v }}\n\n[^n]: ok </#A>\n",
        ),
        (
            "slots",
            1,
            "{$v}: 2.4.0\n\n= A {{ $v }}\n\n![i](a.png)\n^ see </#A-2-4-0>\n\n|= h |\n| </#A-2-4-0> |\n\n:: t </#A-2-4-0>\n: d\n",
            "{$v}: 2.4.0\n\n{#A}\n= A {{ $v }}\n\n![i](a.png)\n^ see </#A>\n\n|= h |\n| </#A> |\n\n:: t </#A>\n: d\n",
        ),
        (
            "title",
            2,
            "{$v}: 2.4.0\n\n= A {{ $v }}\n\n::: note \"T </#A-2-4-0>\"\nx\n:::\n\n::: tabs\n= Tab {{ $v }}\n:::\n",
            "{$v}: 2.4.0\n\n{#A}\n= A {{ $v }}\n\n::: note \"T </#A>\"\nx\n:::\n\n::: tabs\n{#Tab}\n= Tab {{ $v }}\n:::\n",
        ),
        (
            "hash",
            2,
            "{$v}: 2.4.0\n\n# A {{ $v }}\n\n## B {{ $v }} c\n",
            "{$v}: 2.4.0\n\n{#A}\n# A {{ $v }}\n\n{#B-c}\n## B {{ $v }} c\n",
        ),
    ];
    for (name, count, source, expected) in cases {
        let findings: Vec<_> = lint(source, &LintOptions::default())
            .into_iter()
            .filter(|d| d.code == "snippet-in-heading-id")
            .collect();
        assert_eq!(findings.len(), count, "{name}");
        assert_eq!(fixed(source), expected, "{name}");
    }
}

#[test]
fn snippet_in_heading_id_fix_leaves_what_it_cannot_follow() {
    let definition = "{$v}: 2.4\n\n= H {{ $v }}\n\n";
    for tail in [
        "[go](#H-2-4:~:text=foo)\n",
        "```=html\n<a href=\"&#35;H-2-4\">x</a>\n```\n",
        "{{ other.crv }}\n",
    ] {
        let source = definition.to_string() + tail;
        assert_eq!(fixed(&source), source);
    }
    let source = "{$v}: 2.4\n\n%% carve-lint-disable-next-line snippet-in-heading-id\n= A {{ $v }}\n\n= B {{ $v }}\n";
    assert_eq!(fixed(source), source.replace("= B", "{#B}\n= B"));
}
