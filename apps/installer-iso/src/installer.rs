//! The command line: the screens, or `--answers` to install from a file without them.
use std::{path::PathBuf, process::ExitCode, sync::Arc};

use clap::Parser;
use inayos_install_core::{Answers, Console, RealHost, Settings, install};

use crate::app;

/// Installs InayOS from the live USB system. Opens its screens, unless --answers names a file.
#[derive(Parser)]
struct Arguments {
    /// Installs as this TOML answers file describes, without the screens. Erases what its
    /// disk choice erases. Does not reboot.
    #[arg(long)]
    answers: Option<PathBuf>,
    /// The install log, also copied into the new system.
    #[arg(long, default_value = "/var/log/inayos-installer.log")]
    log: PathBuf,
    /// The inayos-setup program that lists the modules of the profile.
    #[arg(long, default_value = Settings::SYSTEM_BINARY)]
    system_binary: PathBuf,
    /// The local pacman repository of the InayOS packages that the new system installs.
    #[arg(long, default_value = Settings::REPOSITORY)]
    repository: PathBuf,
}

pub fn main() -> ExitCode {
    let Arguments {
        answers,
        log,
        system_binary,
        repository,
    } = Arguments::parse();
    match answers {
        Some(answers) => install_from_file(
            answers,
            Settings {
                system_binary,
                repository,
                log_file: Some(log.clone()),
            },
            log,
        ),
        None => screens(app::Options {
            system_binary,
            repository,
            log,
            root: PathBuf::from("/"),
            in_sway: std::env::var_os("SWAYSOCK").is_some(),
        }),
    }
}

fn screens(options: app::Options) -> ExitCode {
    match app::run(options, Arc::new(RealHost)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: the screens could not open: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The exit status of a finished install whose comfort modules did not all pass: the system
/// works, and `inayos-setup install` after the first login tries them again.
const COMFORT_FAILED_EXIT: u8 = 2;

fn install_from_file(answers: PathBuf, settings: Settings, log: PathBuf) -> ExitCode {
    let console = match Console::open(&log) {
        Ok(console) => console,
        Err(error) => {
            eprintln!("error: could not open the log {}: {error}", log.display());
            return ExitCode::FAILURE;
        }
    };
    let answers = match Answers::read(&answers) {
        Ok(answers) => answers,
        Err(error) => {
            console.error(&error.to_string());
            return ExitCode::FAILURE;
        }
    };
    // The install reported where the recovery key file is; the key itself stays off the
    // terminal and the log.
    match install(&answers, &settings, &RealHost, &console) {
        Ok(installed) if installed.comfort_failed => ExitCode::from(COMFORT_FAILED_EXIT),
        Ok(_) => ExitCode::SUCCESS,
        Err(failure) => {
            console.error(&failure.to_string());
            if let Some(file) = &failure.installed.recovery_key_file {
                console.error(&format!(
                    "the encrypted disk opens with the recovery key saved in {}",
                    file.display()
                ));
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    #[test]
    fn the_command_line_is_consistent() {
        super::Arguments::command().debug_assert();
    }
}
