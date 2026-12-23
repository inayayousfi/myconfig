//! Windows: Winget.
use std::fs;

use inayos_utils::{PackageSpec, PackageTool};
use xshell::cmd;

use super::{PackageManager, names};
use crate::{
    Context, ModuleResult,
    support::{powershell, run_elevated, with_temporary_directory},
};

pub(super) struct Winget;

// The exit codes of `winget upgrade -r` when no package has an update.
const NO_PACKAGE_FOUND: i32 = 0x8A15_0014_u32 as i32;
const NO_APPLICABLE_UPDATE: i32 = 0x8A15_002B_u32 as i32;

fn uninstall_with_winget(ctx: &Context, name: &str) -> ModuleResult {
    let silent = ctx.run(cmd!(
        ctx.shell,
        "winget uninstall --id {name} --exact --silent --accept-source-agreements"
    ));
    if silent.is_ok() {
        return Ok(());
    }
    // A silent Windows Installer cannot show the elevation prompt, so it refuses to remove a
    // program installed for every user. Showing the uninstaller's windows is not the first
    // choice, because some then wait for a click.
    ctx.note(&format!(
        "{name} was not removed silently; trying again with its window"
    ));
    ctx.run(cmd!(
        ctx.shell,
        "winget uninstall --id {name} --exact --accept-source-agreements"
    ))
}

/// Uninstalls the Visual Studio Build Tools with their own installer. Winget starts it
/// without its unattended option even when told to be silent, so it waits for a click, and
/// with that option it must already run as administrator.
fn uninstall_build_tools(ctx: &Context) -> ModuleResult {
    // Exit code 3010 means that it worked and Windows must restart to finish.
    run_elevated(
        ctx,
        "$setup = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\\Installer\\setup.exe'; \
         $process = Start-Process -FilePath $setup -Wait -PassThru -ArgumentList 'uninstall', \
         '--productId', 'Microsoft.VisualStudio.Product.BuildTools', \
         '--channelId', 'VisualStudio.17.Release', '--passive', '--norestart'; \
         if ($process.ExitCode -ne 3010) { exit $process.ExitCode }",
    )
}

/// Uninstalls Docker Desktop with its own installer. Winget starts it without its quiet
/// option even when told to be silent, so its window waits for a click on Close at the end.
/// With that option it must already run as administrator.
fn uninstall_docker_desktop(ctx: &Context) -> ModuleResult {
    run_elevated(
        ctx,
        "$setup = Join-Path $env:ProgramFiles 'Docker\\Docker\\Docker Desktop Installer.exe'; \
         $process = Start-Process -FilePath $setup -Wait -PassThru -ArgumentList 'uninstall', '--quiet'; \
         exit $process.ExitCode",
    )
}

/// Uninstalls WSL with its own command, because winget takes out only a part of it and leaves
/// its service running. Started without administrator rights, that command opens its
/// elevation prompt minimized, where a person can miss it.
fn uninstall_wsl(ctx: &Context) -> ModuleResult {
    run_elevated(ctx, "wsl.exe --uninstall; exit $LASTEXITCODE")
}

/// Uninstalls Rustup without the question that it asks on the terminal, which winget leaves
/// unanswered.
fn uninstall_rustup(ctx: &Context) -> ModuleResult {
    let rustup = ctx
        .find_program("rustup.exe")
        .unwrap_or_else(|_| ctx.home.join(".cargo/bin/rustup.exe"));
    ctx.run(cmd!(ctx.shell, "{rustup} self uninstall -y"))
}

/// Uninstalls the program that Windows lists for this user as `title`, whose uninstaller is
/// made with NSIS. Winget starts such an uninstaller without its silent option and reports
/// success at once, while its window still waits for a click.
fn uninstall_nsis(ctx: &Context, title: &str) -> ModuleResult {
    // The uninstaller goes on in a copy of itself, so only the missing entry shows its end.
    powershell(
        ctx,
        &format!(
            "$ErrorActionPreference = 'Stop'; \
             $entry = Get-ChildItem 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall' | \
             Where-Object {{ $_.GetValue('DisplayName') -eq '{title}' }} | Select-Object -First 1; \
             if (-not $entry) {{ throw 'Windows does not list {title} for this user' }}; \
             Start-Process -FilePath $entry.GetValue('UninstallString').Trim('\"') -ArgumentList '/S' -Wait; \
             $end = (Get-Date).AddMinutes(2); \
             while (Test-Path -LiteralPath $entry.PSPath) {{ \
             if ((Get-Date) -ge $end) {{ throw '{title} is still installed' }}; \
             Start-Sleep -Milliseconds 500 }}"
        ),
    )
    .map(drop)
}

/// Adds the folders of the stored machine and user PATH to this process's PATH. A program's
/// installer changes only the stored one, so later modules would not find the program.
fn find_new_programs(ctx: &Context) -> ModuleResult {
    let script = "[Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')";
    let stored = ctx.read(cmd!(
        ctx.shell,
        "powershell.exe -NoLogo -NoProfile -NonInteractive -Command {script}"
    ))?;
    let current = ctx.shell.var("PATH")?;
    ctx.shell
        .set_var("PATH", with_missing_folders(&current, &stored));
    Ok(())
}

/// The PATH `current` followed by the folders of the PATH `stored` that it lacks.
fn with_missing_folders(current: &str, stored: &str) -> String {
    let same = |a: &str, b: &str| {
        a.trim_end_matches('\\')
            .eq_ignore_ascii_case(b.trim_end_matches('\\'))
    };
    let mut folders: Vec<&str> = current.split(';').collect();
    for folder in stored.split(';').map(str::trim) {
        if !folder.is_empty() && !folders.iter().any(|known| same(known, folder)) {
            folders.push(folder);
        }
    }
    folders.join(";")
}

impl PackageManager for Winget {
    /// Winget reads its sources on each command. An earlier run in the same terminal may
    /// have installed programs that this process does not find yet.
    fn refresh(&self, ctx: &Context) -> ModuleResult {
        find_new_programs(ctx)
    }

    fn update(&self, ctx: &Context) -> ModuleResult {
        let status = ctx.status_in_terminal(cmd!(
            ctx.shell,
            "winget upgrade -r --include-unknown --accept-package-agreements --accept-source-agreements"
        ))?;
        match status {
            Some(0 | NO_PACKAGE_FOUND | NO_APPLICABLE_UPDATE) => Ok(()),
            _ => Err("winget did not update every package; its output above names them".into()),
        }
    }

    fn installed(&self, ctx: &Context, spec: PackageSpec) -> ModuleResult<bool> {
        let name = spec.name;
        ctx.succeeds(cmd!(
            ctx.shell,
            "winget list --id {name} --exact --accept-source-agreements"
        ))
    }

    fn install(&self, ctx: &Context, specs: &[PackageSpec]) -> ModuleResult {
        let names = names(specs, PackageTool::Winget)?;
        if names.is_empty() {
            return Ok(());
        }
        let mut packages = Vec::new();
        for name in names {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
            {
                return Err(format!("invalid Winget package identifier: {name}").into());
            }
            packages.push(format!("{{\"PackageIdentifier\":\"{name}\"}}"));
        }
        let manifest = format!(
            "{{\"$schema\":\"https://aka.ms/winget-packages.schema.2.0.json\",\"Sources\":[{{\"Packages\":[{}],\"SourceDetails\":{{\"Argument\":\"https://cdn.winget.microsoft.com/cache\",\"Identifier\":\"Microsoft.Winget.Source_8wekyb3d8bbwe\",\"Name\":\"winget\",\"Type\":\"Microsoft.PreIndexed.Package\"}}}}]}}",
            packages.join(",")
        );
        with_temporary_directory("winget", |directory| {
            let path = directory.join("packages.json");
            fs::write(&path, manifest)?;
            ctx.run(cmd!(ctx.shell, "winget import -i {path} --accept-source-agreements --accept-package-agreements --ignore-unavailable"))
        })?;
        find_new_programs(ctx)
    }

    /// `winget import --ignore-unavailable` skips a package that this machine cannot
    /// install, so the rest of the install goes on.
    fn still_missing(&self, ctx: &Context, spec: PackageSpec) -> ModuleResult {
        ctx.note(&format!("Winget could not install {}", spec.name));
        Ok(())
    }

    fn uninstall(&self, ctx: &Context, specs: &[PackageSpec]) -> ModuleResult {
        for name in names(specs, PackageTool::Winget)? {
            match name {
                "Microsoft.VisualStudio.2022.BuildTools" => uninstall_build_tools(ctx)?,
                "Docker.DockerDesktop" => uninstall_docker_desktop(ctx)?,
                "Microsoft.WSL" => uninstall_wsl(ctx)?,
                "Rustlang.Rustup" => uninstall_rustup(ctx)?,
                "cjpais.Handy" => uninstall_nsis(ctx, "Handy")?,
                "KDE.Kdenlive" => uninstall_nsis(ctx, "Kdenlive")?,
                _ => uninstall_with_winget(ctx, name)?,
            }
        }
        Ok(())
    }

    /// Winget has no reliable query for the packages that depend on another.
    /// Winget reports no dependents, so this is a plain uninstall.
    fn uninstall_with_dependents(&self, ctx: &Context, spec: PackageSpec) -> ModuleResult {
        self.uninstall(ctx, &[spec])
    }

    fn dependents(&self, _ctx: &Context, _spec: PackageSpec) -> ModuleResult<Vec<String>> {
        Ok(Vec::new())
    }

    fn running_kernel(&self, _ctx: &Context) -> ModuleResult<Option<String>> {
        Ok(None)
    }

    fn uninstall_local(&self, _ctx: &Context, name: &str) -> ModuleResult {
        Err(
            format!("{name} is a package built from this repository, which only Arch installs")
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::with_missing_folders;

    #[test]
    fn programs_installed_during_the_run_join_the_end_of_the_path() {
        assert_eq!(
            with_missing_folders(
                r"C:\Tools;C:\Windows\System32",
                r"c:\windows\system32\;C:\Program Files\Git\cmd;;C:\Tools"
            ),
            r"C:\Tools;C:\Windows\System32;C:\Program Files\Git\cmd"
        );
    }
}
