//! Write to a CLI test child's stdin without racing an expected early exit.

use std::io::{self, Write};
use std::process::ChildStdin;

pub trait WriteStdin {
    fn write_all_or_broken_pipe(&mut self, input: &[u8]) -> io::Result<()>;
}

impl WriteStdin for ChildStdin {
    fn write_all_or_broken_pipe(&mut self, input: &[u8]) -> io::Result<()> {
        match self.write_all(input) {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
            result => result,
        }
    }
}
