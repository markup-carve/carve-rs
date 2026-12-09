//! carve#7929 (option A), C2-T-019 and CC-3499: a lint line of an included file
//! ends with its include sites, from the top-level document inward.
use std::process::Command;

#[test]
fn an_included_finding_names_its_include_sites() {
    let dir = std::env::temp_dir().join(format!("carve-7929-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::write(
        dir.join("main.crv"),
        "Top [z][gone].\n\n{{ parts/b.crv }}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("parts/b.crv"),
        "See [x][missing].\n\n{{ c.crv }}\n",
    )
    .unwrap();
    std::fs::write(dir.join("parts/c.crv"), "Go [y](#nope).\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .current_dir(&dir)
        .args(["lint", "main.crv"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<(&str, Option<&str>)> = stdout
        .lines()
        .map(|line| {
            let head = line.split(' ').next().unwrap();
            let sites = line
                .rsplit_once(" (included from ")
                .map(|(_, rest)| rest.strip_suffix(')').unwrap());
            (head, sites)
        })
        .collect();
    assert_eq!(
        lines,
        [
            ("main.crv:1:5:", None),
            ("parts/b.crv:1:5:", Some("main.crv:3:1")),
            ("parts/c.crv:1:4:", Some("main.crv:3:1 > parts/b.crv:3:1")),
        ]
    );
}
