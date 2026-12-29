//! What the guard's programs share: their turn to change the boot, and how they report.
use std::process::ExitCode;

use crate::{
    Error,
    system::{self, RealSystem},
};

/// The exit code of a program that could not do its work at all.
const FAILED_TO_RUN: u8 = 3;

/// Runs `work` while no other program of the guard changes the TPM slots, the record or the
/// boot entries, so none acts on what another one is changing.
pub fn in_turn(
    program: &str,
    work: impl FnOnce(&RealSystem) -> Result<ExitCode, Error>,
) -> ExitCode {
    let _lock = match system::lock() {
        Ok(file) => file,
        Err(error) => {
            eprintln!("{program}: could not lock {}: {error}", system::LOCK_FILE);
            return ExitCode::from(FAILED_TO_RUN);
        }
    };
    finish(program, work(&RealSystem))
}

/// The exit code of `result`, after its error went to the terminal.
pub fn finish(program: &str, result: Result<ExitCode, Error>) -> ExitCode {
    result.unwrap_or_else(|error| {
        eprintln!("{program}: {error}");
        ExitCode::from(FAILED_TO_RUN)
    })
}

/// Writes `lines` to stderr, which pacman and the journal show.
pub fn tell<'a>(program: &str, lines: impl IntoIterator<Item = &'a String>) {
    for line in lines {
        eprintln!("{program}: {line}");
    }
}

pub fn exit_code(passed: bool) -> ExitCode {
    if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
