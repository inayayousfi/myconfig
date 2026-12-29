//! What the update programs do: update the packages of the system, then each installed tool
//! that those packages leave out. Each program lists its updates in the order they run.
//!
//! An update records nothing, so removing a module with `inayos-setup` still undoes its
//! install.
mod choose;
mod tools;

use std::{path::PathBuf, process::ExitCode, time::Instant};

use clap::Parser;
use inayos_system::{Plain, Session, System, SystemResult};
use xshell::Shell;

pub use tools::*;

/// One program or group of programs that updates apart from the others, so its failure
/// stops no other update.
pub struct Update {
    /// What a person types to update only this.
    pub name: &'static str,
    /// What the program shows.
    pub title: &'static str,
    /// Whether this machine has it, whoever installed it.
    pub present: fn(&System) -> SystemResult<bool>,
    pub run: fn(&System) -> SystemResult,
    /// Whether it runs commands through sudo.
    pub sudo: bool,
}

#[derive(Parser)]
#[command(about = "Updates the system's packages, then the tools that they leave out")]
struct Arguments {
    /// Updates only these. Without a name, updates everything on this machine.
    names: Vec<String>,
    /// Shows the updates first, to tick the ones to run.
    #[arg(long, conflicts_with = "names")]
    choose: bool,
}

/// How the updates of one run ended.
pub struct Report {
    pub lines: Vec<String>,
    pub failed: bool,
}

/// Runs the update program of a Linux system.
pub fn main(updates: &[Update]) -> ExitCode {
    let arguments = Arguments::parse();
    finish(run(updates, &arguments.names, arguments.choose))
}

/// Shows how the run ended, and returns the program's exit code.
pub fn finish(result: SystemResult<Option<Report>>) -> ExitCode {
    match result {
        Ok(None) => ExitCode::SUCCESS,
        Ok(Some(report)) => {
            println!("\n{}", report.lines.join("\n"));
            if report.failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The user's home folder.
pub fn home() -> SystemResult<PathBuf> {
    let variable = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    Ok(PathBuf::from(
        std::env::var_os(variable).ok_or_else(|| format!("{variable} is unset"))?,
    ))
}

/// Runs the updates that `names` lists, or all of them without names, and returns nothing
/// when the person chose to run none.
pub fn run(updates: &[Update], names: &[String], choose: bool) -> SystemResult<Option<Report>> {
    let selected = select(updates, names)?;
    let shell = Shell::new()?;
    let home = home()?;
    let system = System::new(&shell, &home, &Plain);
    let (mut selected, failures) = present(&system, &selected);
    if choose {
        let Some(chosen) = choose::choose(&selected)? else {
            return Ok(None);
        };
        selected = chosen;
    }
    let _session = selected
        .iter()
        .any(|update| update.sudo)
        .then(Session::start_interactive)
        .transpose()?;
    let mut report = run_each(&system, &selected);
    report.failed |= !failures.is_empty();
    report.lines.extend(failures);
    Ok(Some(report))
}

/// Fails when `names` holds a name that is not in `updates`.
pub fn check_names(updates: &[Update], names: &[String]) -> SystemResult {
    for name in names {
        if !updates.iter().any(|update| update.name == name) {
            let known: Vec<_> = updates.iter().map(|update| update.name).collect();
            return Err(format!("unknown update {name}; choose from: {}", known.join(", ")).into());
        }
    }
    Ok(())
}

/// The updates that `names` lists, in the program's order; all of them without names.
fn select<'a>(updates: &'a [Update], names: &[String]) -> SystemResult<Vec<&'a Update>> {
    check_names(updates, names)?;
    Ok(updates
        .iter()
        .filter(|update| names.is_empty() || names.iter().any(|name| name == update.name))
        .collect())
}

/// The updates of `selected` that this machine has, and a line for each one that could not
/// tell.
pub fn present<'a>(system: &System, selected: &[&'a Update]) -> (Vec<&'a Update>, Vec<String>) {
    let mut found = Vec::new();
    let mut failures = Vec::new();
    for update in selected {
        match (update.present)(system) {
            Ok(true) => found.push(*update),
            Ok(false) => {}
            Err(error) => failures.push(format!("✗ {}: {error}", update.title)),
        }
    }
    (found, failures)
}

/// Runs each update in turn, and goes on after a failure.
pub fn run_each(system: &System, updates: &[&Update]) -> Report {
    let mut lines = Vec::new();
    let mut failed = false;
    for (index, update) in updates.iter().enumerate() {
        println!("\n[{}/{}] {}", index + 1, updates.len(), update.title);
        let started = Instant::now();
        match (update.run)(system) {
            Ok(()) => lines.push(format!(
                "✓ {} ({} s)",
                update.title,
                started.elapsed().as_secs()
            )),
            Err(error) => {
                failed = true;
                lines.push(format!("✗ {}: {error}", update.title));
            }
        }
    }
    if updates.is_empty() {
        lines.push("There was nothing to update.".to_owned());
    }
    Report { lines, failed }
}

#[cfg(all(test, unix))]
mod tests;
