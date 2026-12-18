//! `carve`: the command line of the 0.2 engine, which the binary runs
//! through [`crate::run_command_line`]. `cli/cli2.rs` runs every command
//! except `call`, the JSON boundary for WASI hosts.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::process::ExitCode;

#[path = "../cli/cli2.rs"]
mod cli2;
#[path = "../cli/git_driver.rs"]
mod git_driver;
#[path = "../cli/migrate_directory.rs"]
pub(crate) mod migrate_directory;

pub(crate) fn run(arguments: impl IntoIterator<Item = OsString>) -> ExitCode {
    let mut checked = Vec::new();
    for argument in arguments {
        // Checked here: no command can read a path that is not UTF-8.
        let Ok(argument) = argument.into_string() else {
            eprintln!("carve[usage]: path is not valid UTF-8");
            return ExitCode::from(2);
        };
        checked.push(argument);
    }
    let status = match checked.first().map(String::as_str) {
        Some("git") => git_driver::run(&checked[1..]),
        Some("region") => cli2::region_command(&checked[1..]),
        Some("call") => call_command(&checked[1..]),
        _ => cli2::run(&checked),
    };
    ExitCode::from(u8::try_from(status).unwrap_or(1))
}

fn call_command(arguments: &[String]) -> i32 {
    if matches!(arguments, [flag] if flag == "--help" || flag == "-h") {
        println!("Usage: carve call\nRead one JSON API request from standard input.");
        return 0;
    }
    let mut request = String::new();
    if std::io::stdin().read_to_string(&mut request).is_err() {
        return 2;
    }
    let response = crate::api::json::call(&request);
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(response.as_bytes());
    let _ = stdout.write_all(b"\n");
    crate::api::json::status(&response)
}
