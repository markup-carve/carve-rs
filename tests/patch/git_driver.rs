//! Exercise Git's actual external diff and low-level merge protocols.
#![cfg(feature = "fs")]
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const FILE: &str = "chapter one.crv";
const CLI: &str = env!("CARGO_BIN_EXE_carve");
struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "carve git {} {} {:?}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        let repo = Self(path);
        repo.git(&["init", "-q", "-b", "trunk"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        let cli = CLI.replace('\\', "/");
        repo.git(&["config", "diff.carve.command", &format!("'{cli}' git diff")]);
        repo.git(&[
            "config",
            "merge.carve.driver",
            &format!("'{cli}' git merge --markers %O %A %B %P"),
        ]);
        repo.save(".gitattributes", "*.crv diff=carve merge=carve\n");
        repo
    }
    fn run(&self, program: &str, args: &[&str], code: i32) -> Output {
        let mut command = Command::new(program);
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        let out = command
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.0.join("empty-config"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{args:?} {out:?}");
        out
    }
    fn git(&self, args: &[&str]) -> String {
        String::from_utf8(self.run("git", args, 0).stdout).unwrap()
    }
    fn save(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }
    fn read(&self) -> String {
        fs::read_to_string(self.0.join(FILE)).unwrap()
    }
    fn commit(&self, text: &str) {
        self.save(FILE, text);
        self.git(&["add", "."]);
        self.git(&["commit", "-qm", "change"]);
    }
}

#[test]
fn git_three_way_merges() {
    for (base, ours, theirs, expected) in [
        ("a\nb\nc\n", "A\nb\nc\n", "a\nb\nC\n", "A\nb\nC\n"),
        ("one two\n", "one\ntwo\n", "one three\n", "one three\n"),
        (
            "- one\n  - two\n",
            "- one\n   - two\n",
            "- one\n  - three\n",
            "- one\n  - three\n",
        ),
        (
            "#   Title\n\nBody\n",
            "= Title\n\nBody\n",
            "#   Title\n\nEdited\n",
            "= Title\n\nEdited\n",
        ),
        ("a\n\nb\n", "A\n\nb\n", "a\n\nB\n", "A\n\nB\n"),
        (
            "a\n",
            "b\n",
            "c\n",
            "<<<<<<< ours\nb\n=======\nc\n>>>>>>> theirs\n",
        ),
    ] {
        let repo = Repo::new();
        repo.commit(base);
        repo.git(&["checkout", "-qb", "topic"]);
        repo.commit(theirs);
        repo.git(&["checkout", "-q", "trunk"]);
        repo.commit(ours);
        let conflict = expected.starts_with("<<<<<<<");
        repo.run("git", &["merge", "--no-edit", "topic"], i32::from(conflict));
        assert_eq!(repo.read(), expected);
        if conflict {
            assert_eq!(repo.git(&["show", &format!(":2:{FILE}")]), ours);
            assert!(repo.git(&["diff", "--cached"]).contains("Unmerged path"));
        }
    }
}

#[test]
fn git_diff_lifecycle() {
    let r = Repo::new();
    r.save(FILE, "one two\n");
    r.git(&["add", "."]);
    assert!(
        r.git(&["diff", "--cached", "--", FILE])
            .contains("add \"/children/0\"")
    );
    r.commit("one two\n");
    r.save(FILE, "one\ntwo\n");
    assert_eq!(r.git(&["diff"]), "");
    r.save(FILE, "one three\n");
    assert!(r.git(&["diff"]).contains("three"));
    r.git(&["update-index", "--force-remove", FILE]);
    assert!(
        r.git(&["diff", "--cached"])
            .contains("remove \"/children/0\"")
    );
}

#[test]
fn preserves_ours() {
    let r = Repo::new();
    r.save("base", "a\n");
    r.save(FILE, "one\ntwo\r\n");
    r.save("other", "one two\n");
    let args = ["git", "merge", "base", FILE, "other", "--help"];
    r.run(CLI, &args, 0);
    r.save("other", "");
    assert!(String::from_utf8_lossy(&r.run(CLI, &args, 1).stderr).contains("delete-edit"));
    fs::write(r.0.join("other"), [255]).unwrap();
    r.run(CLI, &args, 2);
    r.run(CLI, &["git", "merge", "base", FILE, "missing"], 2);
    assert_eq!(r.read(), "one\ntwo\r\n");
}

#[test]
fn previews_and_paths() {
    let r = Repo::new();
    r.save(FILE, "one two\n");
    for text in [
        "one\\\ntwo",
        "{.lead}\none two",
        "[one](url) two",
        "two one",
        &"x".repeat(500),
    ] {
        r.save("after", text);
        let out = r.run(
            CLI,
            &[
                "git",
                "diff",
                "--help\nfile",
                FILE,
                ".",
                ".",
                "after",
                ".",
                ".",
            ],
            0,
        );
        let diff = String::from_utf8(out.stdout).unwrap();
        assert!(diff.starts_with("diff --carve \"--help\\nfile\"\n"));
        assert!(!diff.contains(&"x".repeat(161)));
    }
    r.run(CLI, &["git", "diff", "--json", "extra"], 2);
    r.run(CLI, &["git", "-h"], 0);
    r.run(CLI, &["git", "-V"], 0);
}

#[test]
fn git_rename() {
    let r = Repo::new();
    r.commit("![a](url)\n%% note\n\nBody\n");
    r.git(&["mv", FILE, "new name.crv"]);
    r.save("new name.crv", "![a](url)\n%% note\n\nEdited\n");
    r.git(&["add", "."]);
    assert!(
        r.git(&["diff", "--cached", "-M"])
            .contains("-> \"new name.crv\"")
    );
}

#[test]
fn shared_edits_across_rewrapping_do_not_duplicate_text() {
    let repo = Repo::new();
    repo.save("base", "hello\nworld");
    repo.save(FILE, "hello\nworld!");
    repo.save("other", "Hi world!");
    let result = repo.run(CLI, &["git", "merge", "base", FILE, "other"], 1);
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("delete-edit at \"/children/0/children/2\"")
    );
    assert_eq!(repo.read(), "hello\nworld!");
}

#[test]
fn competing_replacements() {
    let r = Repo::new();
    for (base, ours, theirs) in [
        ("one\ntwo\n", "one\n", "one\nred *bold*\n"),
        ("one\ntwo\n", "one\nred *bold*\n", "one\n"),
        (
            "one *x* two\nthree\n",
            "one *x* [two](a)\nthree\n",
            "one\n*three*\n",
        ),
        (
            "one *x* two\nthree\n",
            "one\n*three*\n",
            "one *x* [two](a)\nthree\n",
        ),
        ("one two\n", "one\nred\n", "one\nblue\n"),
        ("one\ntwo\n", "one\n[two](a)\n", "one\n[two](b)\n"),
        ("one two\n", "one red\n", "one\n[two](b)\n"),
        ("> one\n> two\n", "> one\n> *red*\n", "> one\n> /blue/\n"),
    ] {
        r.save("base", base);
        r.save(FILE, ours);
        r.save("other", theirs);
        r.run(CLI, &["git", "merge", "base", FILE, "other"], 1);
        assert_eq!(r.read(), ours);
        r.run(
            CLI,
            &["git", "merge", "--markers", "base", FILE, "other"],
            1,
        );
        assert_eq!(
            r.read(),
            format!("<<<<<<< ours\n{ours}=======\n{theirs}>>>>>>> theirs\n")
        );
    }
}

#[test]
fn independent_edits() {
    let r = Repo::new();
    for (base, ours, theirs, expected) in [
        (
            "a\nb *x y*\n",
            "A\nb *x\ny*\n",
            "a\nB *x [y](url)*\n",
            "A\nB *x [y](url)*\n",
        ),
        (
            "a\nb *x\ny*\n",
            "A\nb *x y*\n",
            "a\nB *x\n[y](url)*\n",
            "A\nB *x\n[y](url)*\n",
        ),
        (
            "a\nb\nc\n\none two\n",
            "A\nb\nc\n\none\ntwo\n",
            "a\nb\nC\n\none three\n",
            "A\nb\nC\n\none three\n",
        ),
        ("a\nb\nc\n", "A\nb\nc\n", "a\nb\n", "A\nb\n"),
        ("a\nb\n", "a\n", "A\nb\n", "A\n"),
        ("a\nb\n", "ab\n", "a\nB\n", "aB\n"),
        (
            "a\nb *x* c d\n",
            "A b *x* c\nd\n",
            "a\nb *x* c d more\n",
            "A b *x* c d more\n",
        ),
        (
            "a\nb *x\ny*\n",
            "A\nb *X\ny*\n",
            "a\nB *x\nY*\n",
            "A\nB *X\nY*\n",
        ),
        (
            "one\ntwo\n",
            "ONE\ntwo\n",
            "one\n[two](b)\n",
            "ONE\n[two](b)\n",
        ),
    ] {
        r.save("base", base);
        r.save(FILE, ours);
        r.save("other", theirs);
        r.run(
            CLI,
            &["git", "merge", "--markers", "base", FILE, "other"],
            0,
        );
        assert_eq!(r.read(), expected);
    }
}
