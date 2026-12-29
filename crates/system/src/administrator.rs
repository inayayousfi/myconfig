//! PowerShell and administrator rights on Windows.
use std::path::{Path, PathBuf};

use xshell::cmd;

use crate::{System, SystemResult};

pub fn powershell_7(system: &System) -> SystemResult<PathBuf> {
    if let Ok(program) = system.find_program("pwsh.exe") {
        return Ok(program);
    }
    let program_files = system
        .shell
        .var_os("ProgramFiles")
        .ok_or("PowerShell 7 is not on PATH and ProgramFiles is unset")?;
    let program = Path::new(&program_files).join("PowerShell/7/pwsh.exe");
    if !program.is_file() {
        return Err("PowerShell 7 was not found after installation".into());
    }
    Ok(program)
}

/// Runs a PowerShell 7 command and returns its output.
pub fn powershell(system: &System, command: &str) -> SystemResult<String> {
    let pwsh = powershell_7(system)?;
    system.read(cmd!(system.shell, "{pwsh} -NoProfile -Command {command}"))
}

/// `text` as a single-quoted PowerShell string, which expands nothing.
pub fn powershell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Whether this process has Windows administrator rights.
pub fn is_administrator(system: &System) -> SystemResult<bool> {
    let command = "$identity = [Security.Principal.WindowsIdentity]::GetCurrent(); $principal = [Security.Principal.WindowsPrincipal]::new($identity); $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)";
    Ok(powershell(system, command)?.trim() == "True")
}

/// Starts this program again as administrator in a window of its own, with `arguments`, and
/// waits for it. Windows asks for permission once, for everything the program then does.
pub fn restart_elevated(system: &System, arguments: &[&str]) -> SystemResult {
    // `Start-Process -Wait` would also wait for the programs that an installer leaves open.
    // Windows PowerShell runs this, so that PowerShell 7 can be updated meanwhile.
    let script = "try { $process = Start-Process -FilePath $env:INAYOS_PROGRAM -Verb RunAs -ArgumentList $env:INAYOS_ARGUMENTS -PassThru -ErrorAction Stop } catch { 'refused'; exit 1 }; $null = $process.Handle; $process.WaitForExit(); exit $process.ExitCode";
    let (succeeded, output) = system.read_unchecked(
        cmd!(
            system.shell,
            "powershell.exe -NoLogo -NoProfile -NonInteractive -Command {script}"
        )
        .env("INAYOS_PROGRAM", std::env::current_exe()?)
        .env("INAYOS_ARGUMENTS", arguments.join(" ")),
    )?;
    if succeeded {
        Ok(())
    } else if output.trim() == "refused" {
        Err("Windows did not give administrator rights, so nothing was updated".into())
    } else {
        Err("some updates failed; the administrator window named them".into())
    }
}

/// Runs a PowerShell 7 script as administrator through the system's elevation prompt,
/// waits for it, and fails when it exits nonzero. An elevated process does not inherit
/// this one's environment, so the script carries its data inside, quoted with
/// `powershell_quote`. It travels encoded, so no quoting of the command line applies.
pub fn run_elevated(system: &System, script: &str) -> SystemResult {
    let pwsh = powershell_7(system)?;
    let elevate = "$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes(\"`$ErrorActionPreference = 'Stop'`n\" + $env:INAYOS_ELEVATED_SCRIPT)); $process = Start-Process -FilePath $env:INAYOS_PWSH -Verb RunAs -ArgumentList '-NoLogo', '-NoProfile', '-EncodedCommand', $encoded -Wait -PassThru -ErrorAction Stop; if ($process.ExitCode -ne 0) { throw \"The elevated step exited with code $($process.ExitCode)\" }";
    system.run(
        cmd!(system.shell, "{pwsh} -NoProfile -Command {elevate}")
            .env("INAYOS_ELEVATED_SCRIPT", script)
            .env("INAYOS_PWSH", &pwsh),
    )
}
