//! `carve`: the command line of the 0.2 engine.

fn main() -> std::process::ExitCode {
    carve::run_command_line(std::env::args_os().skip(1))
}
