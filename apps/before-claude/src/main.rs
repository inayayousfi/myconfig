//! `inayos-before-claude`: answers the two questions that Claude Code asks before it works in
//! a new place, whether the project is trusted and its first-run setup. The Zsh shortcuts
//! `cco` and `ccor` and the boot rescue run it before they start Claude.
mod state;

use std::{
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use clap::Parser;
use inayos_system::claude::state_file;
use serde_json::{Value, json};

type Error = inayos_system::Error;

/// Trusts the project that holds a folder and marks Claude Code's first-run setup as
/// finished, so Claude starts without asking.
#[derive(Parser)]
struct Arguments {
    /// The folder that Claude is about to start in.
    #[arg(default_value = ".")]
    directory: PathBuf,
}

fn main() -> ExitCode {
    match prepare(&Arguments::parse().directory) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("inayos-before-claude: {error}");
            ExitCode::FAILURE
        }
    }
}

fn prepare(directory: &Path) -> Result<(), Error> {
    let home = std::env::home_dir().ok_or("the home folder is unknown")?;
    let project = project(directory, &home)?;
    let project = project
        .as_deref()
        .map(|path| path.to_str().ok_or("the project's path is not UTF-8"))
        .transpose()?;
    let state = state_file(&home, std::env::var_os("CLAUDE_CONFIG_DIR"));
    state::edit(&state, |state| {
        let mut changed = accept(state, "hasCompletedOnboarding")?;
        if let Some(project) = project {
            let entry = child(child(state, "projects")?, project)?;
            changed |= accept(entry, "hasTrustDialogAccepted")?;
        }
        Ok(changed)
    })
}

/// The object under `key`, created when it is missing.
fn child<'a>(object: &'a mut Value, key: &str) -> Result<&'a mut Value, Error> {
    let fields = object
        .as_object_mut()
        .ok_or("Claude's state has an unknown form")?;
    Ok(fields.entry(key).or_insert_with(|| json!({})))
}

/// Sets `key` to true, and returns whether it was not.
fn accept(object: &mut Value, key: &str) -> Result<bool, Error> {
    let fields = object
        .as_object_mut()
        .ok_or("Claude's state has an unknown form")?;
    Ok(fields.insert(key.to_owned(), json!(true)) != Some(json!(true)))
}

/// The folder whose trust Claude looks up for `directory`: its Git checkout, the main one
/// for a linked worktree, or the folder itself outside Git. Nothing for the home folder,
/// which Claude trusts for one session only, and whose trust would cover everything in it.
fn project(directory: &Path, home: &Path) -> Result<Option<PathBuf>, Error> {
    let directory = directory.canonicalize()?;
    if home.canonicalize().is_ok_and(|home| home == directory) {
        return Ok(None);
    }
    let Some(root) = git(&directory, &["--show-toplevel"]) else {
        return Ok(Some(directory));
    };
    if let Some(common) = git(&directory, &["--path-format=absolute", "--git-common-dir"])
        && let Ok(common) = common.canonicalize()
        && common.is_dir()
        && common.file_name().is_some_and(|name| name == ".git")
    {
        return Ok(common.parent().map(Path::to_owned));
    }
    Ok(Some(root.canonicalize()?))
}

/// The path that `git rev-parse` answers in `directory`, or nothing outside Git or without it.
fn git(directory: &Path, arguments: &[&str]) -> Option<PathBuf> {
    let output = Command::new("git")
        .arg("rev-parse")
        .args(arguments)
        .current_dir(directory)
        .output()
        .ok()?;
    let answer = String::from_utf8(output.stdout).ok()?;
    output
        .status
        .success()
        .then(|| PathBuf::from(answer.trim_end_matches(['\r', '\n'])))
}
