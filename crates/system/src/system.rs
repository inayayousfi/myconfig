//! Running commands, on the running system or inside one that never booted.
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::mpsc,
};

use xshell::{Cmd, Shell};

use crate::{Interaction, SystemResult, Unanswered, files::config_home, find_program};

/// Where a run's changes take effect. The interface chooses it; modules never test it,
/// and the `Context` methods that touch the running system answer for it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RunMode {
    /// On the running system: services start now and the desktop session sees changes.
    #[default]
    Live,
    /// Inside a never-booted system, run by the InayOS installer as the new user. Every
    /// command gets `SYSTEMD_OFFLINE=1`, services are only enabled, and steps that act on
    /// the running system wait until the installed system starts.
    Installer,
}

enum Mode {
    /// Output goes to the person.
    Stream,
    /// Standard output is returned; standard error is kept for the error message.
    Capture,
    /// Output is discarded.
    Quiet,
}

struct Finished {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// `command` with `SYSTEMD_OFFLINE=1`, which tells systemctl and Axidev that the system
/// has not booted. sudo resets the environment, so a `sudo` command also asks it to keep
/// the variable. sudo refuses that request unless the sudoers rule allows every command
/// or carries the `SETENV` tag.
fn offline(command: Command) -> Command {
    let mut command = if Path::new(command.get_program()).file_name() == Some("sudo".as_ref()) {
        let mut kept = Command::new(command.get_program());
        kept.arg("--preserve-env=SYSTEMD_OFFLINE")
            .args(command.get_args());
        for (key, value) in command.get_envs() {
            match value {
                Some(value) => kept.env(key, value),
                None => kept.env_remove(key),
            };
        }
        if let Some(directory) = command.get_current_dir() {
            kept.current_dir(directory);
        }
        kept
    } else {
        command
    };
    command.env("SYSTEMD_OFFLINE", "1");
    command
}

/// The machine that a program works on: its commands, and the person who watches them.
pub struct System<'a> {
    pub shell: &'a Shell,
    pub home: &'a Path,
    io: &'a dyn Interaction,
    run_mode: RunMode,
}

impl<'a> System<'a> {
    pub fn new(shell: &'a Shell, home: &'a Path, io: &'a dyn Interaction) -> Self {
        Self {
            shell,
            home,
            io,
            run_mode: RunMode::Live,
        }
    }

    /// The same system for a run in `mode`.
    #[must_use]
    pub fn with_run_mode(mut self, mode: RunMode) -> Self {
        self.run_mode = mode;
        self
    }

    pub fn interaction(&self) -> &'a dyn Interaction {
        self.io
    }

    pub fn installer_mode(&self) -> bool {
        self.run_mode == RunMode::Installer
    }

    /// Shows a step that installer mode leaves for the installed system's first start.
    pub fn deferred(&self, step: &str) {
        self.io.output(&format!(
            "Deferred until the installed system starts: {step}"
        ));
    }

    // Commands.

    fn execute(&self, cmd: Cmd<'_>, input: Option<&[u8]>, mode: Mode) -> SystemResult<Finished> {
        let display = cmd.to_string();
        self.execute_command(Command::from(cmd), &display, input, mode)
    }

    fn execute_command(
        &self,
        mut command: Command,
        display: &str,
        input: Option<&[u8]>,
        mode: Mode,
    ) -> SystemResult<Finished> {
        if matches!(mode, Mode::Stream) {
            self.io.output(&format!("$ {display}"));
        }
        if self.installer_mode() {
            command = offline(command);
        }
        command.stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        let piped = |quiet: bool| if quiet { Stdio::null() } else { Stdio::piped() };
        let quiet = matches!(mode, Mode::Quiet);
        command.stdout(piped(quiet)).stderr(piped(quiet));
        let mut child = command
            .spawn()
            .map_err(|error| format!("could not start `{display}`: {error}"))?;
        let (lines, received) = mpsc::channel::<String>();
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let stream = matches!(mode, Mode::Stream);
        std::thread::scope(|scope| -> SystemResult {
            let writer = match (input, child.stdin.take()) {
                (Some(input), Some(mut pipe)) => Some(scope.spawn(move || {
                    pipe.write_all(input)?;
                    pipe.flush()
                })),
                _ => None,
            };
            let out_reader = child.stdout.take().map(|pipe| {
                let lines = lines.clone();
                scope.spawn(move || forward(pipe, stream.then_some(lines)))
            });
            let err_reader = child.stderr.take().map(|pipe| {
                let lines = lines.clone();
                scope.spawn(move || forward(pipe, stream.then_some(lines)))
            });
            drop(lines);
            for line in received {
                self.io.output(&line);
            }
            if let Some(reader) = out_reader {
                stdout = reader.join().map_err(|_| "output reader panicked")??;
            }
            if let Some(reader) = err_reader {
                stderr = reader.join().map_err(|_| "output reader panicked")??;
            }
            if let Some(writer) = writer {
                writer.join().map_err(|_| "input writer panicked")??;
            }
            Ok(())
        })?;
        let status = child.wait()?;
        Ok(Finished {
            status,
            stdout,
            stderr,
        })
    }

    fn checked(&self, cmd: Cmd<'_>, input: Option<&[u8]>, mode: Mode) -> SystemResult<Vec<u8>> {
        let display = cmd.to_string();
        self.checked_command(Command::from(cmd), &display, input, mode)
    }

    fn checked_command(
        &self,
        command: Command,
        display: &str,
        input: Option<&[u8]>,
        mode: Mode,
    ) -> SystemResult<Vec<u8>> {
        let finished = self.execute_command(command, display, input, mode)?;
        if !finished.status.success() {
            let detail = String::from_utf8_lossy(&finished.stderr);
            let detail = detail.trim();
            return Err(if detail.is_empty() {
                format!("`{display}` failed: {}", finished.status)
            } else {
                format!("`{display}` failed: {}: {detail}", finished.status)
            }
            .into());
        }
        Ok(finished.stdout)
    }

    /// Runs a command and shows its output.
    pub fn run(&self, cmd: Cmd<'_>) -> SystemResult {
        self.checked(cmd, None, Mode::Stream).map(drop)
    }

    pub fn run_with_input(&self, cmd: Cmd<'_>, input: &[u8]) -> SystemResult {
        self.checked(cmd, Some(input), Mode::Stream).map(drop)
    }

    /// Runs a command and returns its standard output without the final line break.
    pub fn read(&self, cmd: Cmd<'_>) -> SystemResult<String> {
        Ok(text(self.checked(cmd, None, Mode::Capture)?))
    }

    pub fn read_with_input(&self, cmd: Cmd<'_>, input: &[u8]) -> SystemResult<String> {
        Ok(text(self.checked(cmd, Some(input), Mode::Capture)?))
    }

    pub fn read_bytes(&self, cmd: Cmd<'_>) -> SystemResult<Vec<u8>> {
        self.checked(cmd, None, Mode::Capture)
    }

    /// Runs a command and returns its standard output whether or not it succeeded.
    pub fn read_bytes_unchecked(&self, cmd: Cmd<'_>) -> SystemResult<Vec<u8>> {
        Ok(self.execute(cmd, None, Mode::Capture)?.stdout)
    }

    /// Runs a command and returns whether it succeeded, with its standard output.
    pub fn read_unchecked(&self, cmd: Cmd<'_>) -> SystemResult<(bool, String)> {
        let finished = self.execute(cmd, None, Mode::Capture)?;
        Ok((finished.status.success(), text(finished.stdout)))
    }

    /// Runs a command, shows its output, and returns its exit code instead of failing.
    pub fn run_status(&self, cmd: Cmd<'_>) -> SystemResult<Option<i32>> {
        Ok(self.execute(cmd, None, Mode::Stream)?.status.code())
    }

    /// Runs a command without showing its output and returns whether it succeeded.
    pub fn succeeds(&self, cmd: Cmd<'_>) -> SystemResult<bool> {
        Ok(self.execute(cmd, None, Mode::Quiet)?.status.success())
    }

    /// Runs a command that saves through the user's D-Bus session, such as `gsettings set`,
    /// which saves nothing and still succeeds without one. Installer mode has no session
    /// bus, so the command runs under its own `dbus-run-session`, with the user's
    /// configuration folder.
    pub fn run_with_session_bus(&self, cmd: Cmd<'_>) -> SystemResult {
        let display = cmd.to_string();
        let command = Command::from(cmd);
        if !self.installer_mode() {
            return self
                .checked_command(command, &display, None, Mode::Stream)
                .map(drop);
        }
        let mut wrapped = Command::new("dbus-run-session");
        wrapped
            .arg("--")
            .arg(command.get_program())
            .args(command.get_args());
        for (key, value) in command.get_envs() {
            match value {
                Some(value) => wrapped.env(key, value),
                None => wrapped.env_remove(key),
            };
        }
        if let Some(directory) = command.get_current_dir() {
            wrapped.current_dir(directory);
        }
        wrapped.env("XDG_CONFIG_HOME", config_home(self));
        self.checked_command(
            wrapped,
            &format!("dbus-run-session -- {display}"),
            None,
            Mode::Stream,
        )
        .map(drop)
    }

    /// Runs a program that talks to the terminal directly.
    pub fn with_terminal(&self, command: Command) -> SystemResult {
        let display = format!("{command:?}");
        self.give_terminal(command, &display)
    }

    /// Runs a command that shows its own progress in the terminal, such as a system update.
    pub fn run_in_terminal(&self, cmd: Cmd<'_>) -> SystemResult {
        let display = format!("`{cmd}`");
        self.give_terminal(Command::from(cmd), &display)
    }

    /// Runs a command as `run_in_terminal` does, and returns its exit code instead of
    /// failing.
    pub fn status_in_terminal(&self, cmd: Cmd<'_>) -> SystemResult<Option<i32>> {
        let display = format!("`{cmd}`");
        Ok(self.terminal_status(Command::from(cmd), &display)?.code())
    }

    fn terminal_status(&self, mut command: Command, display: &str) -> SystemResult<ExitStatus> {
        if self.installer_mode() {
            command = offline(command);
        }
        Ok(self
            .io
            .with_terminal(&mut command)
            .map_err(|error| format!("could not start {display}: {error}"))?)
    }

    fn give_terminal(&self, command: Command, display: &str) -> SystemResult {
        let status = self.terminal_status(command, display)?;
        if !status.success() {
            return Err(format!("{display} failed: {status}").into());
        }
        Ok(())
    }

    // Interaction.

    pub fn has_terminal(&self) -> bool {
        self.io.has_terminal()
    }

    /// Asks a question that the module needs answered. When nobody can answer, it returns
    /// `Unanswered`, and the runner skips the module if its install returns that error
    /// unchanged.
    pub fn confirm(&self, question: &str) -> Result<bool, Unanswered> {
        self.io.confirm(question)
    }

    /// Asks an optional question after the install itself. Nobody answering counts as a
    /// no, and the runner does not skip the module for it.
    pub fn confirm_optional(&self, question: &str) -> bool {
        self.io.confirm(question).unwrap_or(false)
    }

    pub fn note(&self, message: &str) {
        self.io.note(message);
    }

    pub fn find_program(&self, name: &str) -> SystemResult<PathBuf> {
        Ok(find_program(self.shell, name)?)
    }
}

/// Reads a pipe to the end, sending each line on when the output is streamed.
fn forward(pipe: impl Read, lines: Option<mpsc::Sender<String>>) -> std::io::Result<Vec<u8>> {
    let mut reader = BufReader::new(pipe);
    let mut collected = Vec::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        match &lines {
            Some(lines) => {
                let text = String::from_utf8_lossy(&line);
                let _ = lines.send(text.trim_end_matches(['\n', '\r']).to_owned());
            }
            None => collected.extend_from_slice(&line),
        }
    }
    Ok(collected)
}

fn text(bytes: Vec<u8>) -> String {
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    while text.ends_with(['\n', '\r']) {
        text.pop();
    }
    text
}
