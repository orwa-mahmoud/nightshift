//! The program's own input: whether a terminal is there to ask, and one line from it.

use std::io::{self, BufRead as _, IsTerminal as _};

/// Whether a terminal is there to ask, as for a person's confirmation.
#[must_use]
pub fn is_terminal() -> bool {
    io::stdin().is_terminal()
}

/// One line from the program's input.
///
/// # Errors
/// The input cannot be read.
pub fn read_line() -> io::Result<String> {
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(line)
}
