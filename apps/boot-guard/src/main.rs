//! `inayos-boot-guard`: checks that this system can start, after each update and at each
//! boot. Its pacman hook and its boot service run it as root; `crates/guard` holds its logic.
#[cfg(unix)]
mod run {
    use std::process::ExitCode;

    use clap::Parser;
    use inayos_guard::{
        UpdateOutcome, check_boot, check_update,
        program::{exit_code, finish, in_turn, tell},
        status,
        status::describe,
        system::RealSystem,
    };

    const NAME: &str = "inayos-boot-guard";

    /// The InayOS boot guard, which checks that this system can start.
    #[derive(Parser)]
    enum Command {
        /// Checks the boot files, copies them to the EFI system partition, and writes the
        /// entries of this system and of the previous one.
        CheckUpdate {
            /// Gives this system new tries even when its boot files stayed the same.
            #[arg(long)]
            changed: bool,
        },
        /// Checks the system that just started, and binds the TPM to PCR 7 again after a
        /// temporary TPM slot.
        CheckBoot,
        /// Prints the result of the last checks.
        Status,
    }

    pub fn main() -> ExitCode {
        match Command::parse() {
            // A failed check exits with success: pacman runs this after the transaction,
            // and the failures go to stderr, which pacman shows.
            Command::CheckUpdate { changed } => in_turn(NAME, |system| {
                match check_update(system, changed)? {
                    UpdateOutcome::FromSnapshot => eprintln!(
                        "{NAME}: this system started from a snapshot, so its boot files are not checked and the boot entries stay as they are"
                    ),
                    UpdateOutcome::Checked(report) => {
                        tell(NAME, report.notes.iter().chain(&report.failures));
                        if report.starts_previous {
                            eprintln!("{NAME}: the previous system starts from now on");
                        }
                    }
                }
                Ok(ExitCode::SUCCESS)
            }),
            Command::CheckBoot => in_turn(NAME, |system| {
                let result = check_boot(system)?;
                tell(NAME, result.changes.iter().chain(&result.failures));
                Ok(exit_code(result.passed))
            }),
            Command::Status => finish(
                NAME,
                status(&RealSystem).map(|status| match status {
                    Some(status) => {
                        print!("{}", describe(&status));
                        exit_code(status.passed)
                    }
                    None => {
                        println!("No check has run yet.");
                        ExitCode::FAILURE
                    }
                }),
            ),
        }
    }
}

#[cfg(unix)]
fn main() -> std::process::ExitCode {
    run::main()
}

/// The guard runs on Linux only. Other targets build this so the workspace check covers them.
#[cfg(not(unix))]
fn main() -> std::process::ExitCode {
    eprintln!("inayos-boot-guard runs only on Linux");
    std::process::ExitCode::FAILURE
}
