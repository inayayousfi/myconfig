//! `inayos-recovery-key`: binds the TPM again to each encrypted volume that it no longer
//! opens, after asking for the recovery key once. `crates/guard` holds its logic.
#[cfg(unix)]
mod run {
    use std::process::ExitCode;

    use clap::Parser;
    use inayos_guard::{
        RebindOutcome,
        program::{exit_code, in_turn, tell},
        rebind,
    };

    const NAME: &str = "inayos-recovery-key";

    /// Asks for the recovery key once, and binds the TPM to PCR 7 again on each encrypted
    /// volume that the TPM no longer opens. Run it as root.
    #[derive(Parser)]
    struct Arguments;

    pub fn main() -> ExitCode {
        Arguments::parse();
        in_turn(NAME, |system| {
            Ok(match rebind(system)? {
                RebindOutcome::NotEncrypted => {
                    eprintln!("{NAME}: this system is not encrypted");
                    ExitCode::SUCCESS
                }
                RebindOutcome::AlreadyBound => {
                    eprintln!(
                        "{NAME}: the TPM opens every encrypted volume on this boot, so nothing needs binding"
                    );
                    ExitCode::SUCCESS
                }
                RebindOutcome::Refused(reason) => {
                    eprintln!("{NAME}: nothing was changed: {reason}");
                    ExitCode::FAILURE
                }
                RebindOutcome::Rebound(result) => {
                    tell(NAME, result.changes.iter().chain(&result.failures));
                    exit_code(result.passed)
                }
            })
        })
    }
}

#[cfg(unix)]
fn main() -> std::process::ExitCode {
    run::main()
}

/// The guard runs on Linux only. Other targets build this so the workspace check covers them.
#[cfg(not(unix))]
fn main() -> std::process::ExitCode {
    eprintln!("inayos-recovery-key runs only on Linux");
    std::process::ExitCode::FAILURE
}
