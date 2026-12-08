//! carve-rs#5634: `run_command_line` takes the arguments after the program
//! name and returns the exit status instead of ending the process.

use std::ffi::OsString;
use std::process::ExitCode;

#[test]
fn returns_the_status_of_the_command() {
    assert_eq!(carve::run_command_line(["--version"]), ExitCode::SUCCESS);
    assert_eq!(
        carve::run_command_line(["render", "--no-such-flag"]),
        ExitCode::from(2)
    );
}

#[cfg(unix)]
#[test]
fn a_non_utf8_argument_is_a_usage_error() {
    use std::os::unix::ffi::OsStringExt;
    let path = OsString::from_vec(vec![b'a', 0xff]);
    assert_eq!(carve::run_command_line([path]), ExitCode::from(2));
}
