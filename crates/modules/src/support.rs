//! Helpers shared by several modules and by the runner.
use std::{
    fs,
    path::{Path, PathBuf},
};

use xshell::cmd;

pub(crate) use inayos_system::{
    agent_tool_path, config_home, install_system_file, read_system_bytes, read_system_file,
    temporary_path,
};

use crate::{Context, ModuleResult, Setting};

pub(crate) fn require_file(path: &Path) -> ModuleResult {
    if !fs::metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return Err(format!("required file is missing: {}", path.display()).into());
    }
    Ok(())
}

pub(crate) fn require_executable(path: &Path) -> ModuleResult {
    require_file(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(path)?.permissions().mode() & 0o111 == 0 {
            return Err(format!("required file is not executable: {}", path.display()).into());
        }
    }
    Ok(())
}

pub fn verify_packages(ctx: &Context, packages: &[crate::Package]) -> ModuleResult {
    for (package, spec) in ctx.specs(packages)? {
        if !ctx.packages().installed(ctx, spec)? {
            return Err(format!("package {} ({package:?}) is not installed", spec.name).into());
        }
    }
    Ok(())
}

pub(crate) fn verify_absent(ctx: &Context, packages: &[crate::Package]) -> ModuleResult {
    for (package, spec) in ctx.specs(packages)? {
        if ctx.packages().installed(ctx, spec)? {
            return Err(format!(
                "package {} ({package:?}) should not be installed",
                spec.name
            )
            .into());
        }
    }
    Ok(())
}

pub(crate) fn require_programs(ctx: &Context, programs: &[&str]) -> ModuleResult {
    for program in programs {
        ctx.find_program(program)?;
    }
    Ok(())
}

/// Runs `action` with a new temporary directory, then deletes it.
pub fn with_temporary_directory<T>(
    purpose: &str,
    action: impl FnOnce(&Path) -> ModuleResult<T>,
) -> ModuleResult<T> {
    let directory = temporary_path(purpose);
    fs::create_dir(&directory)?;
    let result = action(&directory);
    match (result, fs::remove_dir_all(&directory)) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) => Err(error),
        (Ok(_), Err(error)) => Err(error.into()),
        (Err(error), Err(cleanup)) => Err(format!(
            "{error}; could not remove {}: {cleanup}",
            directory.display()
        )
        .into()),
    }
}

pub(crate) fn current_user(ctx: &Context) -> ModuleResult<String> {
    let user = ctx.read(cmd!(ctx.shell, "id -un"))?;
    if user.is_empty() || user.chars().any(char::is_whitespace) {
        return Err("could not determine a safe user name".into());
    }
    Ok(user)
}

/// The settings that give a program access to keyboard and virtual input devices, for the
/// user that `configure_input_access` adds to the groups.
pub(crate) fn input_access_settings(ctx: &Context) -> Vec<Setting> {
    let user = current_user(ctx).unwrap_or_default();
    ["input", "uinput"]
        .into_iter()
        .flat_map(|group| {
            [
                Setting::GroupExists {
                    group: group.to_owned(),
                },
                Setting::GroupMember {
                    group: group.to_owned(),
                    user: user.clone(),
                },
            ]
        })
        .collect()
}

pub(crate) fn configure_input_access(ctx: &Context, owner: &str) -> ModuleResult {
    if owner.is_empty()
        || !owner
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(format!("invalid input access owner: {owner}").into());
    }
    require_programs(ctx, &["id", "sudo", "udevadm"])?;
    let sh = ctx.shell;
    let user = current_user(ctx)?;
    for group in ["input", "uinput"] {
        ctx.add(Setting::GroupExists {
            group: group.to_owned(),
        })?;
        ctx.add(Setting::GroupMember {
            group: group.to_owned(),
            user: user.clone(),
        })?;
    }
    // The installed system loads the module at boot from the modules-load.d file.
    let _ = ctx.on_running_system("sudo modprobe uinput", || {
        ctx.run(cmd!(sh, "sudo modprobe uinput"))
    })?;
    ctx.write_system_file(
        &PathBuf::from(format!("/etc/modules-load.d/inayos-{owner}.conf")),
        b"uinput\n",
        "0644",
    )?;
    ctx.write_system_file(
        &PathBuf::from(format!("/etc/udev/rules.d/99-inayos-{owner}.rules")),
        b"KERNEL==\"uinput\", MODE=\"0660\", GROUP=\"uinput\", OPTIONS+=\"static_node=uinput\"\nSUBSYSTEM==\"input\", KERNEL==\"event*\", MODE=\"0660\", GROUP=\"input\"\n",
        "0644",
    )?;
    // The installed system's udev reads the rules when it starts.
    let _ = ctx.on_running_system("sudo udevadm control --reload-rules and trigger", || {
        ctx.run(cmd!(sh, "sudo udevadm control --reload-rules"))?;
        ctx.run(cmd!(
            sh,
            "sudo udevadm trigger --subsystem-match=misc --sysname-match=uinput"
        ))?;
        ctx.run(cmd!(sh, "sudo udevadm trigger --subsystem-match=input"))
    })?;
    Ok(())
}

pub(crate) fn verify_input_access(ctx: &Context, owner: &str) -> ModuleResult {
    for setting in input_access_settings(ctx) {
        if setting.read(ctx)?.is_none() {
            return Err(format!("missing {}", setting.describe()).into());
        }
    }
    for path in [
        format!("/etc/modules-load.d/inayos-{owner}.conf"),
        format!("/etc/udev/rules.d/99-inayos-{owner}.rules"),
    ] {
        if !ctx.succeeds(cmd!(ctx.shell, "sudo test -f {path}"))? {
            return Err(format!("{path} is missing").into());
        }
    }
    Ok(())
}

pub(crate) fn user_runtime_directory(ctx: &Context) -> ModuleResult<PathBuf> {
    Ok(match ctx.shell.var_os("XDG_RUNTIME_DIR") {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => PathBuf::from(format!("/run/user/{}", ctx.read(cmd!(ctx.shell, "id -u"))?)),
    })
}

/// Writes the files of an embedded directory under `destination`, recording each one.
pub fn copy_embedded(
    ctx: &Context,
    files: Vec<&typed_fs_rs::EmbeddedFile>,
    source: &Path,
    destination: &Path,
) -> ModuleResult<usize> {
    let mut copied = 0;
    for file in files {
        let relative = Path::new(file.path_from_root).strip_prefix(source)?;
        ctx.write_file(&destination.join(relative), file.content, file.executable)?;
        copied += 1;
    }
    Ok(copied)
}

/// Checks that each embedded file under `source` has the same contents under `destination`.
pub fn verify_embedded(
    files: Vec<&typed_fs_rs::EmbeddedFile>,
    source: &Path,
    destination: &Path,
) -> ModuleResult {
    for file in files {
        let path = destination.join(Path::new(file.path_from_root).strip_prefix(source)?);
        if fs::read(&path)? != file.content {
            return Err(format!("{} differs from the repository", path.display()).into());
        }
    }
    Ok(())
}

/// The file types a desktop entry declares, from the first directory of `XDG_DATA_DIRS`
/// that has it.
pub(crate) fn desktop_entry_types(ctx: &Context, entry: &str) -> ModuleResult<Vec<String>> {
    let directories = ctx
        .shell
        .var("XDG_DATA_DIRS")
        .ok()
        .filter(|directories| !directories.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let path = directories
        .split(':')
        .map(|directory| Path::new(directory).join("applications").join(entry))
        .find(|path| path.is_file())
        .ok_or_else(|| format!("desktop entry not found: {entry}"))?;
    let contents = fs::read_to_string(&path)?;
    Ok(contents
        .lines()
        .find_map(|line| line.strip_prefix("MimeType="))
        .unwrap_or_default()
        .split(';')
        .filter(|kind| !kind.is_empty())
        .map(str::to_owned)
        .collect())
}

/// The settings that make `entry` the default application for each of `types`.
/// Defaults for other file types stay.
pub(crate) fn default_application_settings(types: &[String]) -> Vec<Setting> {
    types
        .iter()
        .map(|kind| Setting::kde("mimeapps.list", &["Default Applications"], kind))
        .collect()
}

pub(crate) fn set_default_application(
    ctx: &Context,
    entry: &str,
    types: &[String],
) -> ModuleResult {
    for setting in default_application_settings(types) {
        ctx.set(setting, entry)?;
    }
    Ok(())
}

/// Replaces a root-owned file when `edit` changes it, and reports whether it did.
pub(crate) fn edit_system_file(
    ctx: &Context,
    path: &str,
    edit: impl Fn(&str) -> String,
) -> ModuleResult<Option<bool>> {
    let Some(current) = read_system_file(ctx, path)? else {
        return Ok(None);
    };
    let edited = edit(&current);
    if edited == current {
        return Ok(Some(false));
    }
    ctx.write_system_file(Path::new(path), edited.as_bytes(), "0644")?;
    Ok(Some(true))
}
