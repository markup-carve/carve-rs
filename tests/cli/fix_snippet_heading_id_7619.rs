use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn fixed(source: &str, flags: &[&str]) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .arg("fix")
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
        .write_all_or_broken_pipe(source.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        !stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

#[test]
fn snippet_heading_fix_matches_carve_js() {
    let source = "{$v}: 2.4\n\n= Upgrade to Orbit {{ $v }}\n\n[go](#Upgrade-to-Orbit-2-4) and </#Upgrade-to-Orbit-2-4>\n";
    let output = "{$v}: 2.4\n\n{#Upgrade-to-Orbit}\n= Upgrade to Orbit {{ $v }}\n\n[go](#Upgrade-to-Orbit) and </#Upgrade-to-Orbit>\n";
    assert_eq!(fixed(source, &[]), output);
    assert_eq!(fixed(output, &[]), output);
    assert_eq!(
        fixed(source, &["--rules", r#"{"snippet-in-heading-id":"off"}"#]),
        source
    );
}

#[test]
fn an_id_in_a_snippet_value_blocks_no_fix() {
    let source = "{$v}: 2.4\n\n{$w}: [x]{#Orbit}\n\n= Orbit {{ $v }} {{ $w }}\n";
    let output = "{$v}: 2.4\n\n{$w}: [x]{#Orbit}\n\n{#Orbit}\n= Orbit {{ $v }} {{ $w }}\n";
    assert_eq!(fixed(source, &[]), output);
}

#[test]
fn a_fix_takes_no_id_of_a_note_or_a_title() {
    for (id, body) in [
        ("fn1", "a^[n] [go](#fn1)"),
        ("fnref1", "a[^k]\n\n[^k]: n"),
        ("adm-1", "::: note \"T\"\nb\n:::"),
    ] {
        for value in ["B".to_string(), format!("[B]{{#{id}}}")] {
            let heading = format!("= {} {{{{ $v }}}}", id.replace('-', " "));
            let source = format!("{{$v}}: {value}\n\n{heading}\n\n{body}\n");
            assert_eq!(fixed(&source, &[]), source);
            // Nothing else in the document takes the id.
            let free = format!("{{$v}}: {value}\n\n{heading}\n");
            let output = format!("{{$v}}: {value}\n\n{{#{id}}}\n{heading}\n");
            assert_eq!(fixed(&free, &[]), output);
        }
    }
}

#[test]
fn snippet_heading_five_cli_regressions() {
    let cases = [
        (
            "fnorder",
            "{$v}: 2.4.0\n\n= A {{ $v }}\n\nx[^n]\n\n[^n]: t\n\n    = Note {{ $v }}\n\n= B {{ $v }}\n\n</#Note-2-4-0> </#B-2-4-0>\n",
            "{$v}: 2.4.0\n\n{#A}\n= A {{ $v }}\n\nx[^n]\n\n[^n]: t\n\n    {#Note}\n    = Note {{ $v }}\n\n{#B}\n= B {{ $v }}\n\n</#Note> </#B>\n",
        ),
        (
            "unused",
            "{$v}: 2.4.0\n\n= A {{ $v }}\n\nx[^n]\n\n[^m]: unused\n\n    = U {{ $v }}\n\n[^n]: ok </#A-2-4-0>\n",
            "{$v}: 2.4.0\n\n{#A}\n= A {{ $v }}\n\nx[^n]\n\n[^m]: unused\n\n    = U {{ $v }}\n\n[^n]: ok </#A>\n",
        ),
        (
            "slots",
            "{$v}: 2.4.0\n\n= A {{ $v }}\n\n![i](a.png)\n^ see </#A-2-4-0>\n\n|= h |\n| </#A-2-4-0> |\n\n:: t </#A-2-4-0>\n: d\n",
            "{$v}: 2.4.0\n\n{#A}\n= A {{ $v }}\n\n![i](a.png)\n^ see </#A>\n\n|= h |\n| </#A> |\n\n:: t </#A>\n: d\n",
        ),
        (
            "title",
            "{$v}: 2.4.0\n\n= A {{ $v }}\n\n::: note \"T </#A-2-4-0>\"\nx\n:::\n\n::: tabs\n= Tab {{ $v }}\n:::\n",
            "{$v}: 2.4.0\n\n{#A}\n= A {{ $v }}\n\n::: note \"T </#A>\"\nx\n:::\n\n::: tabs\n{#Tab}\n= Tab {{ $v }}\n:::\n",
        ),
        (
            "hash",
            "{$v}: 2.4.0\n\n# A {{ $v }}\n\n## B {{ $v }} c\n",
            "{$v}: 2.4.0\n\n{#A}\n# A {{ $v }}\n\n{#B-c}\n## B {{ $v }} c\n",
        ),
    ];
    for (name, source, expected) in cases {
        assert_eq!(fixed(source, &[]), expected, "{name}");
    }
}
