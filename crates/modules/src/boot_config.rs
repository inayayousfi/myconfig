//! Edits of the initramfs hooks in `/etc/mkinitcpio.conf` and the kernel options in
//! `/etc/kernel/cmdline`, and the check of what the initramfs images hold, shared by the
//! modules that change the boot.
use std::path::Path;

use xshell::cmd;

use crate::{Context, ModuleResult, Setting, support::read_system_file};

pub(crate) const MKINITCPIO_CONFIG: &str = "/etc/mkinitcpio.conf";
/// The kernel options of the system. The boot guard starts the kernel with them, and
/// mkinitcpio puts them into the unified kernel image of an encrypted system, where the
/// InayOS installer writes the file.
pub(crate) const KERNEL_CMDLINE: &str = "/etc/kernel/cmdline";

/// The initramfs images in /boot whose files lack `program`, a path inside the image such
/// as `usr/lib/systemd/systemd-volatile-root`.
pub(crate) fn images_without(ctx: &Context, program: &str) -> ModuleResult<Vec<String>> {
    let sh = ctx.shell;
    let listed = ctx.read(cmd!(
        sh,
        "sudo find /boot/ -maxdepth 1 -type f -name initramfs-*.img -printf %f\\n"
    ))?;
    let mut missing = Vec::new();
    for name in listed.lines() {
        let image = format!("/boot/{name}");
        let contents = ctx.read(cmd!(sh, "sudo lsinitcpio {image}"))?;
        if !contents
            .lines()
            .any(|line| line.trim().trim_start_matches("./") == program)
        {
            missing.push(image);
        }
    }
    Ok(missing)
}

/// Where the InayOS installer mounts the EFI system partition.
const ESP: &str = "/efi";

/// The mount point of the EFI system partition, or `None` when it is not mounted there.
pub(crate) fn esp(ctx: &Context) -> ModuleResult<Option<&'static Path>> {
    let (mounted, filesystem) = ctx.read_unchecked(cmd!(
        ctx.shell,
        "findmnt --noheadings --output FSTYPE --mountpoint {ESP}"
    ))?;
    // The partition can be mounted twice at the same place inside `arch-chroot`, so findmnt
    // can list one line per mount.
    let fat = filesystem.lines().any(|line| line.trim() == "vfat");
    Ok((mounted && fat).then_some(Path::new(ESP)))
}

/// The kernel options that mount the root filesystem of `entry`, the root line of
/// `/etc/fstab` as `findmnt --raw --output SOURCE,FSTYPE,OPTIONS` prints it.
fn root_options(entry: &str) -> ModuleResult<String> {
    let fields: Vec<&str> = entry.split_whitespace().collect();
    let [source, filesystem, options] = fields[..] else {
        return Err(format!("could not read the root entry of /etc/fstab: {entry}").into());
    };
    // A device name such as /dev/sda2 can name another disk after a disk is added.
    if !source.starts_with("UUID=") && !source.starts_with("PARTUUID=") {
        return Err(
            format!("the root entry of /etc/fstab names {source}, not a UUID or PARTUUID").into(),
        );
    }
    let mut kernel = vec![format!("root={source}"), "rw".to_owned()];
    if filesystem == "btrfs"
        && let Some(subvolume) = options
            .split(',')
            .find_map(|option| option.strip_prefix("subvol="))
    {
        kernel.push(format!("rootflags=subvol={subvolume}"));
    }
    Ok(kernel.join(" "))
}

/// The kernel options that mount the root of `/etc/fstab`, as the line of a new
/// `/etc/kernel/cmdline`.
pub(crate) fn root_cmdline(ctx: &Context) -> ModuleResult<String> {
    let entry = ctx.read(cmd!(
        ctx.shell,
        "findmnt --fstab --noheadings --raw --output SOURCE,FSTYPE,OPTIONS --mountpoint /"
    ))?;
    let options = root_options(entry.lines().next().unwrap_or_default())?;
    Ok(format!("{options}\n"))
}

/// Puts `options` into `/etc/kernel/cmdline`, and reports whether it changed. Each one is
/// its own recorded setting, so removing a module leaves the options of the others.
pub(crate) fn set_kernel_options(ctx: &Context, options: &[String]) -> ModuleResult<bool> {
    let changed = !missing_kernel_options(ctx, options)?.is_empty();
    for option in options {
        let (name, value) = name_and_value(option);
        let setting = Setting::KernelOption {
            name: name.to_owned(),
        };
        ctx.set(setting, value)?;
    }
    Ok(changed)
}

/// Those of `options` that `/etc/kernel/cmdline` lacks.
pub(crate) fn missing_kernel_options(
    ctx: &Context,
    options: &[String],
) -> ModuleResult<Vec<String>> {
    let cmdline = read_system_file(ctx, KERNEL_CMDLINE)?.unwrap_or_default();
    let present: Vec<&str> = cmdline.split_whitespace().collect();
    Ok(options
        .iter()
        .filter(|option| !present.contains(&option.as_str()))
        .cloned()
        .collect())
}

fn name_and_value(option: &str) -> (&str, &str) {
    option.split_once('=').unwrap_or((option, ""))
}

/// The value of the option `name` in `cmdline`, the one line of `/etc/kernel/cmdline`.
pub(crate) fn option_in(cmdline: &str, name: &str) -> Option<String> {
    cmdline
        .split_whitespace()
        .map(name_and_value)
        .find(|(other, _)| *other == name)
        .map(|(_, value)| value.to_owned())
}

pub(crate) fn without_option(cmdline: &str, name: &str) -> String {
    let kept: Vec<&str> = cmdline
        .split_whitespace()
        .filter(|option| name_and_value(option).0 != name)
        .collect();
    format!("{}\n", kept.join(" "))
}

/// `cmdline` with the option `name` at its end, in place of an earlier value of it.
pub(crate) fn with_option(cmdline: &str, name: &str, value: &str) -> String {
    let kept = without_option(cmdline, name);
    let separator = if value.is_empty() { "" } else { "=" };
    format!("{} {name}{separator}{value}\n", kept.trim_end())
}

fn hook_setting(hook: &str) -> Setting {
    Setting::InitramfsHook {
        hook: hook.to_owned(),
    }
}

/// Records the initramfs rebuild before a hook change, so `remove` rebuilds once the
/// hook is back as it was.
fn record_rebuild(ctx: &Context) -> ModuleResult {
    ctx.record_undo_command(Path::new("sudo"), &["mkinitcpio", "-P"])
}

/// Puts `hook` right after `after` unless the hook list already has it, and reports
/// whether it changed the list. The hook is its own recorded setting, so another
/// module's hook change in the same run stays apart from it.
pub(crate) fn add_initramfs_hook(ctx: &Context, hook: &str, after: &str) -> ModuleResult<bool> {
    let setting = hook_setting(hook);
    if setting.read(ctx)?.is_some() {
        return Ok(false);
    }
    record_rebuild(ctx)?;
    ctx.set(setting, after)?;
    Ok(true)
}

/// Applies `edit` to the hook list of each `HOOKS=(...)` line.
fn edit_hooks(config: &str, edit: impl Fn(&mut Vec<String>)) -> String {
    config
        .split_inclusive('\n')
        .map(|line| {
            let body = line.trim_end_matches('\n');
            let Some(list) = body.strip_prefix("HOOKS=(") else {
                return line.to_owned();
            };
            let Some((hooks, rest)) = list.split_once(')') else {
                return line.to_owned();
            };
            let mut hooks: Vec<String> = hooks.split_whitespace().map(str::to_owned).collect();
            edit(&mut hooks);
            format!("HOOKS=({}){rest}{}", hooks.join(" "), &line[body.len()..])
        })
        .collect()
}

pub(crate) fn has_hook(config: &str, hook: &str) -> bool {
    config.lines().any(|line| {
        line.strip_prefix("HOOKS=(")
            .and_then(|list| list.split_once(')'))
            .is_some_and(|(hooks, _)| hooks.split_whitespace().any(|name| name == hook))
    })
}

pub(crate) fn without_hook(config: &str, hook: &str) -> String {
    edit_hooks(config, |hooks| hooks.retain(|name| name != hook))
}

/// The hook that comes right before `hook`, empty when `hook` is first, or `None` when
/// the list does not have `hook`.
pub(crate) fn hook_before(config: &str, hook: &str) -> Option<String> {
    config.lines().find_map(|line| {
        let (hooks, _) = line.strip_prefix("HOOKS=(")?.split_once(')')?;
        let hooks: Vec<&str> = hooks.split_whitespace().collect();
        let position = hooks.iter().position(|name| *name == hook)?;
        Some(
            position
                .checked_sub(1)
                .map_or("", |before| hooks[before])
                .to_owned(),
        )
    })
}

/// Puts `hook` right after `after`, or first when `after` is empty, moving it when the
/// list already has it elsewhere.
pub(crate) fn with_hook_after(config: &str, hook: &str, after: &str) -> ModuleResult<String> {
    if !after.is_empty() && !has_hook(config, after) {
        return Err(format!("{MKINITCPIO_CONFIG} has no {after} hook to put {hook} after").into());
    }
    Ok(edit_hooks(&without_hook(config, hook), |hooks| {
        let position = hooks
            .iter()
            .position(|name| name == after)
            .map_or(0, |position| position + 1);
        hooks.insert(position, hook.to_owned());
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOOKS: &str = "# vim:set ft=sh\nMODULES=()\nHOOKS=(base systemd autodetect microcode kms modconf block keyboard sd-vconsole plymouth filesystems fsck)\n";

    #[test]
    fn options_join_the_kernel_command_line_once_and_replace_earlier_values() {
        let edited = with_option(
            "root=/dev/mapper/system rootflags=subvol=@ rw vt.default_red=9\n",
            "quiet",
            "",
        );
        let edited = with_option(&edited, "vt.default_red", "1,2");
        assert_eq!(
            edited,
            "root=/dev/mapper/system rootflags=subvol=@ rw quiet vt.default_red=1,2\n"
        );
        assert_eq!(with_option(&edited, "vt.default_red", "1,2"), edited);
        assert_eq!(
            option_in(&edited, "root").as_deref(),
            Some("/dev/mapper/system")
        );
        assert_eq!(option_in(&edited, "quiet").as_deref(), Some(""));
        assert_eq!(
            without_option(&edited, "quiet"),
            "root=/dev/mapper/system rootflags=subvol=@ rw vt.default_red=1,2\n"
        );
    }

    #[test]
    fn only_the_named_hook_leaves_the_list() {
        let edited = without_hook(HOOKS, "plymouth");
        assert_eq!(
            edited,
            "# vim:set ft=sh\nMODULES=()\nHOOKS=(base systemd autodetect microcode kms modconf block keyboard sd-vconsole filesystems fsck)\n"
        );
        assert!(!has_hook(&edited, "plymouth"));
        assert_eq!(without_hook(&edited, "plymouth"), edited);
    }

    #[test]
    fn a_hook_goes_back_right_after_the_hook_it_followed() {
        assert_eq!(
            hook_before(HOOKS, "plymouth").as_deref(),
            Some("sd-vconsole")
        );
        assert_eq!(hook_before(HOOKS, "base").as_deref(), Some(""));
        assert_eq!(hook_before(HOOKS, "sd-bootvine"), None);
        let without = without_hook(HOOKS, "plymouth");
        assert_eq!(
            with_hook_after(&without, "plymouth", "sd-vconsole").unwrap(),
            HOOKS
        );
        let edited = with_hook_after(&without, "sd-bootvine", "systemd").unwrap();
        assert!(edited.contains("HOOKS=(base systemd sd-bootvine autodetect microcode"));
        assert_eq!(
            with_hook_after(&edited, "sd-bootvine", "systemd").unwrap(),
            edited
        );
        assert!(with_hook_after(&without, "plymouth", "missing").is_err());
    }
}
