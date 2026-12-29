//! AutoHotkey scripts, started at logon when the compiled script is present.
use std::path::{Path, PathBuf};

use embedded_dotfiles::WINDOWS_ASSETS;
use typed_fs_rs::EmbeddedDirectory;

use inayos_modules::{
    Context, Footprint, Module, ModuleResult, Need, copy_embedded, verify_embedded,
};
use inayos_system::{powershell, powershell_quote};

use crate::startup::{StartupShortcut, startup_directory, write_startup_shortcut};

pub struct AutoHotkey;

const SOURCE: &str = "dotfiles/AutoHotkey";
const SHORTCUT: &str = "inayos-autohotkey.lnk";

fn executable(ctx: &Context) -> PathBuf {
    ctx.home.join("AutoHotkey").join("inayos.exe")
}

/// Stops the running script, because Windows neither replaces nor deletes the file of a
/// running program. The installer has the same process name, so the path tells them apart.
fn stop(ctx: &Context, executable: &Path) -> ModuleResult {
    if !executable.is_file() {
        return Ok(());
    }
    let path = powershell_quote(&executable.display().to_string());
    powershell(
        ctx,
        &format!(
            "Get-Process -Name inayos -ErrorAction SilentlyContinue | Where-Object Path -ieq {path} | \
             ForEach-Object {{ Stop-Process -InputObject $_ -Force; [void]$_.WaitForExit(10000) }}"
        ),
    )
    .map(drop)
}

impl Module for AutoHotkey {
    fn name(&self) -> &'static str {
        "autohotkey"
    }

    fn needs(&self) -> &'static [Need] {
        &[]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint::default()
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        let destination = ctx.home.join("AutoHotkey");
        let files = WINDOWS_ASSETS.dotfiles.AutoHotkey.files();
        let executable = executable(ctx);
        let current = WINDOWS_ASSETS.dotfiles.AutoHotkey.inayos_exe.content;
        if executable.is_file() && std::fs::read(&executable)? != current {
            stop(ctx, &executable)?;
            ctx.note("The new AutoHotkey script starts at the next logon");
        }
        if copy_embedded(ctx, files, Path::new(SOURCE), &destination)? == 0 {
            return Err("AutoHotkey resources are missing from the binary".into());
        }
        if !executable.is_file() {
            return Ok(());
        }
        write_startup_shortcut(
            ctx,
            &StartupShortcut {
                name: SHORTCUT,
                target: &executable,
                arguments: "",
                working_directory: &destination,
                description: "",
                minimized: false,
            },
        )
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        let destination = ctx.home.join("AutoHotkey");
        verify_embedded(
            WINDOWS_ASSETS.dotfiles.AutoHotkey.files(),
            Path::new(SOURCE),
            &destination,
        )?;
        if executable(ctx).is_file() && !startup_directory(ctx)?.join(SHORTCUT).is_file() {
            return Err("the AutoHotkey startup shortcut is missing".into());
        }
        Ok(())
    }

    fn remove(&self, ctx: &Context) -> ModuleResult {
        stop(ctx, &executable(ctx))
    }
}
