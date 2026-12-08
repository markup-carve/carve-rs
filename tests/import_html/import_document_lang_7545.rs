//! C2-T-034: a document `lang` or `dir` never refuses an import alone (carve#7545).
//! Ports carve-js#6197; the inputs include those of CC-2954 to CC-2959.
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

const PAGE: &str = "<!doctype html>\n<html lang=\"de\"><head><title>T</title></head><body><p>y</p></body></html>\n";

fn import(args: &[&str], html: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["import", "--from", "html"])
        .args(args)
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
        .write_all_or_broken_pipe(html.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn lost(field: &str) -> String {
    format!("<stdin>: warning field-unspellable Carve source cannot spell the document {field}\n")
}

#[test]
fn a_whole_page_imports_and_reports_each_loss() {
    let stderr = format!(
        "<stdin>:1:1: warning import-element-dropped Doctype dropped\n\
         <stdin>:2:17: warning import-element-dropped HTML head dropped\n{}",
        lost("lang")
    );
    assert_eq!(import(&[], PAGE), (0, "y\n".into(), stderr));
}

#[test]
fn a_lang_or_dir_on_html_or_body_imports() {
    let both = lost("lang") + &lost("dir");
    for (html, stderr) in [
        (
            r#"<html dir="rtl"><body><p>y</p></body></html>"#,
            lost("dir"),
        ),
        (r#"<body lang="de" dir="ltr"><p>y</p></body>"#, both.clone()),
        (
            r#"<html lang="en"><body lang="de"><p>y</p></body></html>"#,
            lost("lang"),
        ),
        (
            r#"<html lang="en" dir="rtl"><body lang="de" dir="ltr"><p>y</p></body></html>"#,
            both,
        ),
    ] {
        assert_eq!(import(&[], html), (0, "y\n".into(), stderr), "{html}");
    }
}

#[test]
fn strict_losses_still_fail_the_file() {
    for html in [PAGE, r#"<html lang="de"><body><p>y</p></body></html>"#] {
        let (status, stdout, stderr) = import(&["--strict-losses"], html);
        assert_eq!((status, stdout.as_str()), (1, ""));
        assert!(stderr.starts_with("carve[render-loss]:"), "{stderr}");
    }
}

/// C2-T-034 (carve#7524): another writer loss is reported beside the source too.
#[test]
fn another_writer_loss_writes_the_nearest_source() {
    let html = r#"<html lang="de"><body><table><tr><th>A</th><th scope="row">B</th></tr><tr><td>1</td><td>2</td></tr></table></body></html>"#;
    for args in [&[][..], &["--max-render-losses", "0"]] {
        let (status, stdout, stderr) = import(args, html);
        assert_eq!(
            (status, stdout.as_str()),
            (
                0,
                "{body-rows=1 body-header-rows=1}\n| A | B |\n| 1 | 2 |\n"
            )
        );
        assert!(!stderr.starts_with("carve["), "{stderr}");
    }
}
