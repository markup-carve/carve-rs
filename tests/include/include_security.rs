//! Containment and limits of include expansion with the file resolver
//! (C2-N-011 to C2-N-014, C2-N-064 to C2-N-068).
use crate::cli_stdin::WriteStdin;
use carve::include::{Cause, IncludeAnswer, Includes, Request, fs};
use carve::options::RenderOptions;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Tree {
    base: PathBuf,
}

impl Tree {
    fn new(name: &str) -> Self {
        let base = std::env::temp_dir().join(format!("carve-sec-{}-{name}", std::process::id()));
        std::fs::create_dir_all(base.join("root")).unwrap();
        std::fs::create_dir_all(base.join("outside")).unwrap();
        std::fs::write(base.join("outside/secret.crv"), "TOP SECRET\n").unwrap();
        Tree {
            base: std::fs::canonicalize(&base).unwrap(),
        }
    }

    fn file(&self, rel: &str, bytes: &[u8]) -> &Self {
        let p = self.base.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
        self
    }

    fn root(&self) -> PathBuf {
        self.base.join("root")
    }

    fn render(&self, entry: &str) -> carve::Rendered {
        let mut inc = Includes::new(fs::resolver(&self.root()).unwrap());
        inc.file = Some("main.crv".into());
        let opts = {
            let mut value = RenderOptions::default();
            value.includes = Some(inc);
            value
        };
        carve::render_with_diagnostics(entry, &opts)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// C2-N-068: no host path in any message, and nothing of the secret in the output.
fn assert_sealed(t: &Tree, out: &carve::Rendered) {
    let host = t.base.display().to_string();
    assert!(!out.html.contains("TOP SECRET"), "{}", out.html);
    for d in &out.diagnostics {
        assert!(!d.message.contains(&host), "{}", d.message);
    }
}

fn codes(out: &carve::Rendered) -> Vec<String> {
    out.codes()
        .into_iter()
        .filter(|c| c != "include-unresolved")
        .collect()
}

#[test]
fn c2_n_012_traversal_out_of_the_root_is_refused() {
    let t = Tree::new("traversal");
    for entry in [
        "{{ ../outside/secret.crv }}",
        "{{ a/../../outside/secret.crv }}",
        "{{ ../outside/missing.crv }}",
        "{{ https://x.org/a.crv }}",
    ] {
        let out = t.render(entry);
        assert_eq!(codes(&out), ["include-outside-root"], "{entry}");
        assert_sealed(&t, &out);
    }
    let abs = format!(
        "{{{{ \"{}\" }}}}",
        t.base.join("outside/secret.crv").display()
    );
    let out = t.render(&abs);
    assert_eq!(codes(&out), ["include-outside-root"]);
    assert!(!out.html.contains("TOP SECRET"));
}

#[cfg(unix)]
#[test]
fn c2_n_013_symbolic_links_out_of_the_root_are_refused() {
    let t = Tree::new("links");
    std::os::unix::fs::symlink(t.base.join("outside"), t.root().join("dir")).unwrap();
    std::os::unix::fs::symlink(t.base.join("outside/secret.crv"), t.root().join("file.crv"))
        .unwrap();
    for entry in [
        "{{ dir/secret.crv }}",
        "{{ file.crv }}",
        "{{ dir/missing.crv }}",
    ] {
        let out = t.render(entry);
        assert_eq!(codes(&out), ["include-outside-root"], "{entry}");
        assert_sealed(&t, &out);
    }
    std::os::unix::fs::symlink(t.root().join("inner.crv"), t.root().join("alias.crv")).unwrap();
    t.file("root/inner.crv", b"Inner.\n");
    assert_eq!(t.render("{{ alias.crv }}").html, "<p>Inner.</p>");
}

#[test]
fn c2_n_013_inside_the_root_missing_and_unreadable_are_told_apart() {
    let t = Tree::new("causes");
    std::fs::create_dir_all(t.root().join("dir.crv")).unwrap();
    assert_eq!(codes(&t.render("{{ missing.crv }}")), ["include-not-found"]);
    assert_eq!(codes(&t.render("{{ dir.crv }}")), ["include-unreadable"]);
}

#[cfg(unix)]
#[test]
fn c2_n_013_special_include_targets_are_refused_without_blocking() {
    use std::sync::mpsc;
    use std::time::Duration;

    let t = Tree::new("special-targets");
    let pipe = t.root().join("pipe.crv");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    std::os::unix::fs::symlink(&pipe, t.root().join("pipe-link.crv")).unwrap();
    let _socket = std::os::unix::net::UnixListener::bind(t.root().join("socket.crv")).unwrap();
    std::fs::create_dir(t.root().join("directory.crv")).unwrap();
    std::os::unix::fs::symlink("loop-b.crv", t.root().join("loop-a.crv")).unwrap();
    std::os::unix::fs::symlink("loop-a.crv", t.root().join("loop-b.crv")).unwrap();
    t.file("root/regular.crv", b"Regular.\n");

    for path in ["pipe.crv", "pipe-link.crv", "socket.crv", "directory.crv"] {
        let root = t.root();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let resolver = fs::resolver(&root).unwrap();
            let request = carve::include::Request::new(
                path,
                None,
                &serde_json::Value::Null,
                Some("main.crv"),
            );
            let _ = sender.send(resolver(&request));
        });
        assert_eq!(
            receiver
                .recv_timeout(Duration::from_secs(3))
                .expect("resolver blocked"),
            Err(carve::include::Cause::Unreadable),
            "{path}"
        );
        let out = t.render(&format!("{{{{ {path} }}}}"));
        assert_eq!(out.html, format!("<p>{{{{ {path} }}}}</p>"));
        assert_eq!(codes(&out), ["include-unreadable"], "{path}");
    }
    assert_eq!(
        codes(&t.render("{{ loop-a.crv }}")),
        ["include-outside-root"]
    );
    assert_eq!(t.render("{{ regular.crv }}").html, "<p>Regular.</p>");
}

#[cfg(unix)]
#[test]
fn c2_n_013_cli_render_returns_for_a_fifo() {
    use std::time::{Duration, Instant};

    let t = Tree::new("fifo-cli");
    t.file("root/main.crv", b"{{ pipe.crv }}\n");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(t.root().join("pipe.crv"))
            .status()
            .unwrap()
            .success()
    );
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_carve"))
        .arg("render")
        .arg(t.root().join("main.crv"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("carve render blocked on a FIFO include");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"<p>{{ pipe.crv }}</p>\n");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr.matches("include-unresolved").count(), 1, "{stderr}");
}

#[test]
fn c2_n_011_binary_content_is_not_text() {
    let t = Tree::new("binary");
    t.file("root/bin.dat", &[0x61, 0xFF, 0x62])
        .file("root/nul.crv", b"a\0b\n");
    for entry in ["{{ bin.dat }}", "{{ nul.crv }}"] {
        let out = t.render(entry);
        assert_eq!(codes(&out), ["include-non-text"], "{entry}");
        assert!(!out.html.contains('\u{FFFD}'));
    }
}

#[test]
fn c2_n_065_a_file_over_the_budget_is_refused() {
    let t = Tree::new("budget");
    let big = vec![b'a'; carve::tables::INCLUDE_BYTES + 1];
    t.file("root/big.crv", &big).file("root/small.crv", b"S\n");
    let out = t.render("{{ big.crv }}\n\n{{ small.crv }}");
    assert_eq!(codes(&out), ["include-budget"]);
    assert!(
        out.html.ends_with("<p>S</p>"),
        "{}",
        &out.html[out.html.len() - 40..]
    );
}

/// Renders `entry` over `files`, whose names are their ids, and counts the resolver calls.
fn render_counted(
    entry: &str,
    files: &[(&str, String)],
    count: Option<usize>,
) -> (carve::Rendered, usize) {
    let files: HashMap<String, String> = files
        .iter()
        .map(|(name, text)| ((*name).to_string(), text.clone()))
        .collect();
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&calls);
    let mut inc = Includes::new(Arc::new(move |request: &Request<'_>| {
        seen.fetch_add(1, Ordering::Relaxed);
        files
            .get(request.path)
            .map(|text| IncludeAnswer::new(text.as_str(), request.path))
            .ok_or(Cause::NotFound)
    }));
    inc.count = count.unwrap_or(inc.count);
    let mut opts = RenderOptions::default();
    opts.includes = Some(inc);
    let out = carve::render_with_diagnostics(entry, &opts);
    (out, calls.load(Ordering::Relaxed))
}

#[test]
fn c2_n_067_include_1000_is_the_last_that_calls_the_resolver() {
    let files = [("a", "x\n".to_string())];
    // A raised count does not lift the cap.
    for count in [None, Some(5000)] {
        let (out, calls) = render_counted(&"{{ a }}\n\n".repeat(1000), &files, count);
        assert!(codes(&out).is_empty());
        assert_eq!(calls, 1000);
        let (out, calls) = render_counted(&"{{ a }}\n\n".repeat(1001), &files, count);
        assert_eq!(codes(&out), ["include-budget"]);
        assert_eq!(calls, 1000);
        assert_eq!(
            out.diagnostics[0].message,
            "Include \"a\" was not expanded: the document reaches the cap of 1000 includes."
        );
        assert!(out.html.ends_with("<p>{{ a }}</p>"));
    }
}

#[test]
fn c2_n_067_refused_and_nested_includes_count_and_an_earlier_cause_keeps_its_code() {
    let files = [
        ("a", "{{ b }}\n\n{{ gone }}\n".to_string()),
        ("b", "x\n".to_string()),
    ];
    let entry = "{{ a @lines:5-2 }}\n\n{{ a }}\n\n{{ a @lines:5-2 }}\n\n{{ b }}";
    let (out, calls) = render_counted(entry, &files, Some(4));
    assert_eq!(
        codes(&out),
        [
            "include-option-invalid",
            "include-not-found",
            "include-option-invalid",
            "include-budget"
        ]
    );
    assert_eq!(calls, 3);
    assert_eq!(
        render_counted("{{ b }}", &files, Some(0)).0.html,
        "<p>{{ b }}</p>"
    );
}

#[test]
fn c2_n_067_files_that_include_each_other_end_at_the_cap() {
    let names: Vec<String> = (0..12).map(|i| format!("f{i}")).collect();
    let all = names
        .iter()
        .map(|name| format!("x\n\n{{{{ {name} }}}}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let mesh: Vec<_> = names.iter().map(|n| (n.as_str(), all.clone())).collect();
    let chain: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), format!("{{{{ f{} }}}}\n\n", i + 1).repeat(8)))
        .collect();
    for files in [mesh, chain] {
        let (_, calls) = render_counted("{{ f0 }}", &files, None);
        assert!(calls <= 1000, "{calls}");
    }
}

#[test]
fn c2_n_066_a_cycle_is_read_once_on_its_chain() {
    let t = Tree::new("cycle");
    t.file("root/main.crv", b"{{ a.crv }}\n")
        .file("root/a.crv", b"A\n\n{{ b.crv }}\n")
        .file("root/b.crv", b"B\n\n{{ a.crv }}\n\n{{ main.crv }}\n");
    let out = t.render("{{ a.crv }}");
    assert_eq!(codes(&out), ["include-cycle", "include-cycle"]);
    assert_eq!(out.html.matches("<p>A</p>").count(), 1);
}

#[test]
fn c2_n_064_a_chain_stops_at_the_depth_limit() {
    let t = Tree::new("depth");
    for i in 0..20 {
        t.file(
            &format!("root/f{i}.crv"),
            format!("L{i}\n\n{{{{ f{}.crv }}}}\n", i + 1).as_bytes(),
        );
    }
    let out = t.render("{{ f0.crv }}");
    assert_eq!(codes(&out), ["include-depth"]);
    assert!(out.html.contains("<p>L15</p>") && !out.html.contains("<p>L16</p>"));
}

#[test]
fn c2_n_014_a_root_that_is_not_absolute_is_refused() {
    assert!(fs::resolver(Path::new("relative/root")).is_err());
}

/// C2-N-004, C2-N-010: the command line expands an entry file against its own
/// directory, standard input only under a named root, and nothing with `--no-includes`.
#[test]
fn c2_n_004_command_line_roots() {
    let t = Tree::new("cli");
    t.file("root/main.crv", b"{{ ch/a.crv }}\n")
        .file("root/ch/a.crv", b"A.\n\n{{ ../../outside/secret.crv }}\n");
    let bin = env!("CARGO_BIN_EXE_carve");
    let main = t.root().join("main.crv");
    let run = |args: &[&str], stdin: Option<&[u8]>| {
        let mut child = std::process::Command::new(bin)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        if let Some(input) = stdin {
            child
                .stdin
                .take()
                .unwrap()
                .write_all_or_broken_pipe(input)
                .unwrap();
        }
        drop(child.stdin.take());
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    };
    let file = main.to_str().unwrap();
    let root = t.root();
    let root = root.to_str().unwrap();
    assert!(run(&[file], None).starts_with("<p>A.</p>\n<p>{{ ../../outside/secret.crv }}</p>"));
    assert_eq!(
        run(&["--no-includes", file], None),
        "<p>{{ ch/a.crv }}</p>\n"
    );
    assert_eq!(run(&[], Some(b"{{ ch/a.crv }}")), "<p>{{ ch/a.crv }}</p>\n");
    assert!(run(&["--include-root", root], Some(b"{{ ch/a.crv }}")).starts_with("<p>A.</p>"));
}
