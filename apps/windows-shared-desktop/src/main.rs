//! `inayos-windows-shared-desktop`: moves shared desktop items as administrator, for
//! `inayos-windows-setup`.
use std::{path::PathBuf, process::ExitCode};

use clap::Parser;
use inayos_shared_desktop::{move_back_described, move_listed};

#[derive(Parser)]
#[command(about = "Moves the shared desktop items for inayos-windows-setup, as administrator")]
enum Step {
    /// Moves the shared items onto DESKTOP, writing each move to RECORD. Replaces an item
    /// already there only when the JSON list in REPLACE names its shared item.
    Move {
        record: PathBuf,
        desktop: PathBuf,
        replace: PathBuf,
    },
    /// Undoes the move described in CHANGE.
    MoveBack { change: PathBuf },
}

fn main() -> ExitCode {
    let result = match Step::parse() {
        Step::Move {
            record,
            desktop,
            replace,
        } => move_listed(&record, &desktop, &replace),
        Step::MoveBack { change } => move_back_described(&change),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
