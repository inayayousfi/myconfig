//! Shortcuts that Windows opens at logon.
use std::path::{Path, PathBuf};

use inayos_modules::{Context, ModuleResult};
use inayos_system::{powershell, powershell_7};
use xshell::cmd;

pub(crate) fn startup_directory(ctx: &Context) -> ModuleResult<PathBuf> {
    let startup = powershell(ctx, "[Environment]::GetFolderPath('Startup')")?;
    if startup.is_empty() {
        return Err("Windows Startup directory is unavailable".into());
    }
    Ok(PathBuf::from(startup))
}

/// A shortcut in the Startup folder, which Windows opens at logon.
pub(crate) struct StartupShortcut<'a> {
    /// The file name in the Startup folder, ending in `.lnk`.
    pub name: &'a str,
    pub target: &'a Path,
    pub arguments: &'a str,
    pub working_directory: &'a Path,
    pub description: &'a str,
    /// Opens the target's window minimized.
    pub minimized: bool,
}

/// Writes `shortcut` after recording what its path held, and checks that Windows saved
/// its target and arguments.
pub(crate) fn write_startup_shortcut(ctx: &Context, shortcut: &StartupShortcut) -> ModuleResult {
    let path = startup_directory(ctx)?.join(shortcut.name);
    ctx.record_path(&path)?;
    // A saved shortcut holds backslashes, and the script compares it with this path.
    let target = shortcut.target.display().to_string().replace('/', "\\");
    let pwsh = powershell_7(ctx)?;
    let script = "$ErrorActionPreference = 'Stop'; $shell = New-Object -ComObject WScript.Shell; $link = $shell.CreateShortcut($env:INAYOS_SHORTCUT); $link.TargetPath = $env:INAYOS_SHORTCUT_TARGET; $link.Arguments = $env:INAYOS_SHORTCUT_ARGUMENTS; $link.WorkingDirectory = $env:INAYOS_SHORTCUT_DIRECTORY; $link.Description = $env:INAYOS_SHORTCUT_DESCRIPTION; $link.WindowStyle = [int]$env:INAYOS_SHORTCUT_WINDOW; $link.Save(); $saved = $shell.CreateShortcut($env:INAYOS_SHORTCUT); if ($saved.TargetPath -ine $env:INAYOS_SHORTCUT_TARGET -or $saved.Arguments -cne $env:INAYOS_SHORTCUT_ARGUMENTS) { throw 'The saved shortcut does not match its target' }";
    // WScript.Shell window styles: 1 opens normally, 7 opens minimized.
    let window = if shortcut.minimized { "7" } else { "1" };
    ctx.run(
        cmd!(ctx.shell, "{pwsh} -NoProfile -Command {script}")
            .env("INAYOS_SHORTCUT", &path)
            .env("INAYOS_SHORTCUT_TARGET", &target)
            .env("INAYOS_SHORTCUT_ARGUMENTS", shortcut.arguments)
            .env("INAYOS_SHORTCUT_DIRECTORY", shortcut.working_directory)
            .env("INAYOS_SHORTCUT_DESCRIPTION", shortcut.description)
            .env("INAYOS_SHORTCUT_WINDOW", window),
    )?;
    if !path.is_file() {
        return Err(format!("the startup shortcut {} was not created", path.display()).into());
    }
    Ok(())
}
