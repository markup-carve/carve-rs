//! carve#9042: `flatten` writes the definitions and later metadata blocks of a file that is included in a container
//! at the top level, directly after the outermost block that holds the include (C2-T-047).
use std::path::PathBuf;
use std::process::Command;

const NOTE: &str = "hi[^n]\n\n[^n]: note\n";

/// Writes `main` and `files` and runs `args` on `main`: the status, standard output and standard error.
fn carve(name: &str, command: &str, main: &str, files: &[(&str, &str)]) -> (i32, String, String) {
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "carve-9042-{}-{name}-{command}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for (file, text) in files.iter().chain(&[("m.crv", main)]) {
        std::fs::write(dir.join(file), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .current_dir(&dir)
        .args([command, "m.crv"])
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// `flatten` writes `want`, which renders as `main` does.
fn flattens(name: &str, main: &str, files: &[(&str, &str)], want: &str) {
    let (status, flat, stderr) = carve(name, "flatten", main, files);
    assert_eq!((status, flat.as_str()), (0, want), "{name}: {stderr}");
    let flat_html = carve(&format!("{name}-flat"), "render", &flat, &[]);
    assert_eq!(carve(name, "render", main, files), flat_html, "{name}");
}

#[test]
fn a_note_follows_the_outermost_block() {
    let cases = [
        ("quote", "> {{ a.crv }}\n", "> hi[^n]\n\n[^n]: note\n"),
        (
            "item",
            "- x\n\n  {{ a.crv }}\n- y\n",
            "- x\n\n  hi[^n]\n- y\n\n[^n]: note\n",
        ),
        ("only-item", "- {{ a.crv }}\n", "- hi[^n]\n\n[^n]: note\n"),
        (
            "div",
            "::: a\n{{ a.crv }}\n:::\n",
            "::: a\nhi[^n]\n:::\n\n[^n]: note\n",
        ),
        (
            "item-in-quote",
            "> - x\n>\n>   {{ a.crv }}\n",
            "> - x\n>\n>   hi[^n]\n\n[^n]: note\n",
        ),
        (
            "description",
            ":: t\n: {{ a.crv }}\n",
            ":: t\n: hi[^n]\n\n[^n]: note\n",
        ),
        (
            "footnote",
            "r[^o]\n\n[^o]: {{ a.crv }}\n\nend\n",
            "r[^o]\n\n[^o]: hi[^n]\n\n[^n]: note\n\nend\n",
        ),
        (
            "caption",
            "> {{ a.crv }}\n^ cap\n\nend\n",
            "> hi[^n]\n^ cap\n\n[^n]: note\n\nend\n",
        ),
        (
            "top-level",
            "a\n\n{{ a.crv }}\n\nb\n",
            "a\n\nhi[^n]\n\n[^n]: note\n\nb\n",
        ),
    ];
    for (name, main, want) in cases {
        flattens(name, main, &[("a.crv", NOTE)], want);
    }
}

#[test]
fn every_definition_and_later_metadata_moves_in_document_order() {
    let all = "---\nt: 1\n---\n\n[^n]: note\n\nhi[^n] [t][l] HT {{ $v }} [@k]\n\n{$v}: one\n\n[l]: http://x\n\n\
               ---yaml\nk: v\n---\n\n*[HT]: hyper\n\nbye\n\n[@k]: Knuth\n";
    let want = "> hi[^n] [t][l] HT {{ $v }} [@k]\n>\n> bye\n\n[^n]: note\n\n{$v}: one\n\n[l]: http://x\n\n\
                ---yaml\nk: v\n---\n\n*[HT]: hyper\n\n[@k]: Knuth\n\nend\n";
    flattens("all", "> {{ a.crv }}\n\nend\n", &[("a.crv", all)], want);
    // CC-9821.
    flattens(
        "metadata",
        "- x\n\n  {{ a.crv }}\n",
        &[("a.crv", "y\n\n---yaml\nk: v\n---\n")],
        "- x\n\n  y\n\n---yaml\nk: v\n---\n",
    );
}

#[test]
fn the_first_snippet_still_wins() {
    // CC-9820.
    flattens(
        "first",
        "> {{ s.crv }}\n\n{$v}: two\n",
        &[("s.crv", "v {{ $v }}\n\n{$v}: one\n")],
        "> v {{ $v }}\n\n{$v}: one\n\n{$v}: two\n",
    );
    // CC-9824: the definitions that a selection adds stand behind the ones it takes.
    flattens(
        "selection",
        "> {{ s.crv @lines:3-5 }}\n",
        &[("s.crv", "{$v}: one\n\n{$v}: two\n\nv {{ $v }}\n")],
        "> v {{ $v }}\n\n{$v}: two\n\n{$v}: one\n",
    );
}

#[test]
fn definitions_of_nested_files_follow_the_block_or_note_that_held_them() {
    let inner = ("i.crv", "in[^i]\n\n[^i]: inner\n");
    flattens(
        "nested-include",
        "> {{ a.crv }}\n",
        &[("a.crv", "a[^n]\n\n{{ i.crv }}\n\n[^n]: note\n"), inner],
        "> a[^n]\n>\n> in[^i]\n\n[^i]: inner\n\n[^n]: note\n",
    );
    flattens(
        "nested-note",
        "> {{ a.crv }}\n",
        &[
            (
                "a.crv",
                "hi[^n] [t][z]\n\n[^n]: {{ i.crv }}\n\n[z]: http://z\n",
            ),
            inner,
        ],
        "> hi[^n] [t][z]\n\n[^n]: in[^i]\n\n[^i]: inner\n\n[z]: http://z\n",
    );
    flattens(
        "top-level-include",
        "{{ a.crv }}\n\nend\n",
        &[("a.crv", "> {{ i.crv }}\n\nb\n"), inner],
        "> in[^i]\n\n[^i]: inner\n\nb\n\nend\n",
    );
}

#[test]
fn only_the_divs_that_stay_lengthen_the_run() {
    // CC-9822.
    flattens(
        "div-stays",
        "::: a\n{{ c.crv }}\n:::\n",
        &[("c.crv", "::: a\nx\n:::\n")],
        ":::: a\n::: a\nx\n:::\n::::\n",
    );
    // CC-9825.
    flattens(
        "div-moves",
        "::: a\n{{ f.crv }}\n:::\n",
        &[("f.crv", "hi[^n]\n\n[^n]: ::: a\n  x\n  :::\n")],
        "::: a\nhi[^n]\n:::\n\n[^n]: ::: a\n  x\n  :::\n",
    );
}

#[test]
fn blocks_around_a_moved_definition_stay_apart() {
    flattens(
        "lists",
        "::: a\n{{ a.crv }}\n:::\n",
        &[("a.crv", "> a[^n]\n\n[^n]: note\n\n> b\n")],
        "::: a\n> a[^n]\n\n> b\n:::\n\n[^n]: note\n",
    );
    flattens(
        "empty",
        "> {{ a.crv }}\n",
        &[("a.crv", "[^n]: note\n")],
        ">\n\n[^n]: note\n",
    );
}

/// CC-9828 to CC-9830.
#[test]
fn a_body_that_an_include_empties_holds_a_comment() {
    let note = ("note.crv", "[^n]: note\n");
    let metadata = ("meta.crv", "---yaml\nk: v\n---\n\n---yaml\nl: w\n---\n");
    let defs = "{$v}: one\n\n[@k]: Knuth\n\n*[HT]: hyper\n\n[l]: /u\n";
    let cases = [
        ("item", "- {{ note.crv }}\n", "- %%\n\n[^n]: note\n"),
        (
            "middle-item",
            "- a\n- {{ note.crv }}\n- c\n\nend\n",
            "- a\n- %%\n- c\n\n[^n]: note\n\nend\n",
        ),
        (
            "ordered-item",
            ". {{ note.crv }}\n. b\n",
            ". %%\n. b\n\n[^n]: note\n",
        ),
        (
            "task-item",
            "- [x] {{ note.crv }}\n- [ ] b\n",
            "- [x] %%\n- [ ] b\n\n[^n]: note\n",
        ),
        (
            "task-item-of-every-definition",
            "- [x] {{ defs.crv }}\n",
            "- [x] %%\n\n{$v}: one\n\n[@k]: Knuth\n\n*[HT]: hyper\n\n[l]: /u\n",
        ),
        (
            "item-in-quote",
            "> - {{ note.crv }}\n",
            "> - %%\n\n[^n]: note\n",
        ),
        (
            "description",
            ":: t\n: {{ note.crv }}\n: e\n",
            ":: t\n: %%\n: e\n\n[^n]: note\n",
        ),
        (
            "item-in-note",
            "r[^o]\n\n[^o]: - {{ note.crv }}\n",
            "r[^o]\n\n[^o]: - %%\n\n[^n]: note\n",
        ),
        (
            "note",
            "r[^o]\n\n[^o]: {{ note.crv }}\n\nend\n",
            "r[^o]\n\n[^o]: {%%}\n\n[^n]: note\n\nend\n",
        ),
        (
            "note-of-an-empty-file",
            "r[^o]\n\n[^o]: {{ empty.crv }}\n",
            "r[^o]\n\n[^o]: {%%}\n",
        ),
        (
            "metadata",
            "- {{ meta.crv }}\n",
            "- %%\n\n---yaml\nl: w\n---\n",
        ),
        ("empty-file", "- {{ empty.crv }}\n- b\n", "- %%\n- b\n"),
    ];
    for (name, main, want) in cases {
        let files = [note, metadata, ("defs.crv", defs), ("empty.crv", "")];
        flattens(&format!("emptied-{name}"), main, &files, want);
    }
}

#[test]
fn one_key_in_two_containers_is_refused() {
    // CC-9823.
    let main = "> {{ a.crv }}\n\n> {{ a.crv }}\n";
    let (status, flat, stderr) = carve("twice", "flatten", main, &[("a.crv", NOTE)]);
    assert_eq!((status, flat.as_str()), (1, ""));
    assert!(stderr.starts_with("carve[flatten-changed]:"), "{stderr}");
}
