//! carve#8817, carve#8818 and carve-js#6915; the sources equal those of `fix-references-8817.test.ts` in carve-js.
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn fix(input: &str, flags: &[&str]) -> (String, String) {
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
        .write_all_or_broken_pipe(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn a_reference_that_resolves_before_the_fix_resolves_after_it() {
    for source in [
        "See [**N**].\n\nSee [x][**N**].\n\n[**N**]: /u\n",
        "See [~~N~~].\n\nSee ![~~N~~][].\n\n[~~N~~]: /u\n",
        "[**N**]: /u\n\nSee [x][**N**].\n\nSee [**N**][].\n",
        "[**N**]\n\n[**N**]: /u\n[*N*]: /v\n\n[x][*N*]\n",
        "[x [**N**]][**M**]\n\n[**M**] [**N**]\n\n[**M**]: /m\n[**N**]: /n\n",
    ] {
        let (output, errors) = fix(source, &[]);
        assert_eq!(output, source);
        assert!(!errors.contains("fixed "), "{source:?}: {errors}");
        assert!(errors.contains("markdown-str"), "{source:?}: {errors}");
    }
}

#[test]
fn a_fix_outside_a_kept_label_is_made() {
    for (source, expected) in [
        (
            "# N a\n\n[**N** [a](/x)][]\n\n**b**\n",
            "# N a\n\n[**N** [a](/x)][]\n\n*b*\n",
        ),
        (
            "# Q ##\n\n# N ##\n\n[see </#Q>][N]\n",
            "# Q\n\n# N ##\n\n[see </#Q>][N]\n",
        ),
        (
            "[**N**] and ~~old~~.\n\n[**N**]: /u\n",
            "[**N**] and {~old~}.\n\n[**N**]: /u\n",
        ),
        (
            "[**N**] and **old**.\n\n[**N**]: /u\n",
            "[**N**] and *old*.\n\n[**N**]: /u\n",
        ),
        (
            "[**x**][**N**]\n\n[**N**]\n\n[**N**]: /u\n",
            "[*x*][**N**]\n\n[**N**]\n\n[**N**]: /u\n",
        ),
        (
            "[^**f**] [**N**]\n\n[**N**]: /u\n\n[^**f**]: **foot**\n",
            "[^**f**] [**N**]\n\n[**N**]: /u\n\n[^**f**]: *foot*\n",
        ),
        (
            "[**N**]: /u\n\n# **N**\n\n[**N**]\n",
            "[**N**]: /u\n\n# *N*\n\n[**N**]\n",
        ),
        (
            "*[HTML]: Hy\n\n~~one~~\n\n~~a~~HTML~~s~~.\n\n**two**\n",
            "*[HTML]: Hy\n\n{~one~}\n\n~~a~~HTML~~s~~.\n\n*two*\n",
        ),
        (
            "*[HTML]: H\n\n~~one~~\n\n[HTML](/u)**b** x\n",
            "*[HTML]: H\n\n{~one~}\n\n[HTML](/u)**b** x\n",
        ),
        (
            "[**N**] [**N**][]\n\n[**N**]: /u\n\n# **N**\n",
            "[**N**] [**N**][]\n\n[**N**]: /u\n\n# *N*\n",
        ),
        (
            "# a ##\n\n~~x~~ **b**\n\n# a\n\nSee [a][].\n",
            "# a ##\n\n{~x~} *b*\n\n# a\n\nSee [a][].\n",
        ),
        (
            "# **N**\n\nSee [**N**][] and [**N**][].\n",
            "# *N*\n\nSee [*N*][] and [*N*][].\n",
        ),
        (
            "**~~a~~** [**N**]\n\n[**N**]: /u\n",
            "*{~a~}* [**N**]\n\n[**N**]: /u\n",
        ),
    ] {
        assert_eq!(fix(source, &[]).0, expected);
        assert_eq!(fix(expected, &[]).0, expected);
    }
}

#[test]
fn a_block_around_a_kept_label_is_rewritten() {
    let (output, _) = fix(
        "> a\n+\nb [**N**] ~~c~~\n\n[**N**]: /u\n",
        &["--rules", r#"{"plus-attach":"on"}"#],
    );
    assert_eq!(output, "> a\n>\n> b [**N**] {~c~}\n\n[**N**]: /u\n");
}

#[test]
fn the_bullets_of_a_list_stay_alike() {
    let (output, _) = fix(
        "+ one\n+ see [**N**]\n\n[**N**]: /u\n",
        &["--rules", r#"{"djot-plus-bullet":"on"}"#],
    );
    assert_eq!(output, "- one\n- see [**N**]\n\n[**N**]: /u\n");
}

#[test]
fn a_fix_right_behind_a_reference_is_left_out() {
    let (output, _) = fix("[y]:kbd[b]\n\n:kbd[c]\n\n[y]: /u\n", &["--upgrade"]);
    assert_eq!(output, "[y]:kbd[b]\n\n[c]{kbd}\n\n[y]: /u\n");
}

#[test]
fn a_reference_keeps_its_target_over_an_include() {
    let dir = std::env::temp_dir().join(format!("carve-fix-references-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("s.crv"), "[**N**]: /s\n").unwrap();
    let main = dir.join("main.crv");
    for (source, text) in [
        ("# **N**\n\n{{ i.crv }}\n", "See [x][**N**].\n"),
        ("# **N**\n\n# *N*\n\n{{ i.crv }}\n", "See [x][*N*]\n"),
        ("# **N**\n\n[*N*][]\n\n{{ i.crv }}\n", "# *N*\n"),
        (
            "# **N**\n\n{{ s.crv }}\n\n{{ i.crv }}\n\n# *N*\n",
            "See [x][**N**].\n",
        ),
        (
            "{{ i.crv }}\n\n[**N**][] [*N*][]\n\n[*N*]: /main\n",
            "# **N**\n",
        ),
        ("# N ##\n\n{{ i.crv }}\n", "[[a](/x)][N]\n"),
    ] {
        std::fs::write(dir.join("i.crv"), text).unwrap();
        std::fs::write(&main, format!("{source}\n~~old~~\n")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_carve"))
            .arg("fix")
            .arg(&main)
            .output()
            .unwrap();
        let output = String::from_utf8(output.stdout).unwrap();
        assert_eq!(output, format!("{source}\n{{~old~}}\n"));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_the_heading_stays_where_a_link_would_come_to_stand_in_another_one() {
    for text in [
        "[[a][x]][N]\n\n[x]: /x\n",
        "[[a](/x)][N]\n",
        "[see </#X> b][N]\n\n# X\n",
        "[see <https://e.org> b][N]\n",
    ] {
        let source = format!("# N ##\n\n~~old~~\n\n{text}");
        assert_eq!(fix(&source, &[]).0, source.replace("~~old~~", "{~old~}"));
    }
}

#[test]
fn only_the_heading_stays_that_a_link_names_by_its_id() {
    let source = "# a_N_b\n\n~~old~~\n\n[t](#a-N-b)\n";
    let (output, _) = fix(
        source,
        &["--rules", r#"{"djot-intraword-underscore":"on"}"#],
    );
    assert_eq!(output, source.replace("~~old~~", "{~old~}"));
}

#[test]
fn an_edit_that_leaves_its_own_finding_is_left_out() {
    assert_eq!(fix("~{~\n", &["--upgrade"]).0, "~{~\n");
}

#[test]
fn many_fixes_behind_a_label_are_made() {
    let source = format!(
        "See [**N**].\n\n{}[**N**]: /u\n",
        "New :kbd[b] two.\n\n".repeat(300)
    );
    let (output, _) = fix(&source, &["--upgrade"]);
    assert_eq!(output, source.replace(":kbd[b]", "[b]{kbd}"));
}
