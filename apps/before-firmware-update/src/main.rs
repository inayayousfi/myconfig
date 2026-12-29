//! `inayos-before-firmware-update`: gives each encrypted volume a temporary TPM slot, so the
//! disk still opens after a firmware or Secure Boot database update. fwupd's service runs it
//! as root; `crates/guard` holds its logic.
#[cfg(unix)]
mod run {
    use std::process::ExitCode;

    use clap::Parser;
    use inayos_guard::{
        prepare_firmware_update,
        program::{exit_code, in_turn, tell},
    };

    const NAME: &str = "inayos-before-firmware-update";

    /// Adds a temporary TPM slot to each encrypted volume before a firmware or Secure Boot
    /// database update. The boot guard removes it at the next good boot.
    #[derive(Parser)]
    struct Arguments;

    pub fn main() -> ExitCode {
        Arguments::parse();
        in_turn(NAME, |system| {
            Ok(match prepare_firmware_update(system)? {
                None => {
                    eprintln!(
                        "{NAME}: this system is not encrypted, so a firmware update needs no temporary TPM slot"
                    );
                    ExitCode::SUCCESS
                }
                Some(result) => {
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
    eprintln!("inayos-before-firmware-update runs only on Linux");
    std::process::ExitCode::FAILURE
}
