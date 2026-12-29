//! What starts InayOS: the firmware starts systemd-boot, which shows no menu and starts the
//! entries that the boot guard writes. The module puts systemd-boot on the EFI system
//! partition, unless the kernel module put a signed one there, and gives it its firmware
//! boot entry. It also makes a changed system that fails to start restart by itself, so
//! systemd-boot can count its tries.
//!
//! Only an installer-mode run sets the start of the machine up. A running system without it
//! keeps the boot manager it has.
//!
//! Each file is under `dotfiles/assets/boot-loader`, installed at the same path under `/`.
use std::path::{Path, PathBuf};

use embedded_dotfiles::BOOT_LOADER_ASSETS;
use typed_fs_rs::{EmbeddedDirectory, EmbeddedFile};
use xshell::cmd;

use crate::{
    Context, Footprint, Kernel, Module, ModuleResult, Need, Package, ServiceScope,
    boot_config::{esp, images_without, missing_kernel_options, set_kernel_options},
    support::{install_system_file, read_system_bytes, verify_packages},
};

pub struct BootLoader;

impl BootLoader {
    pub const NAME: &'static str = "boot-loader";
}

const PACKAGES: &[Package] = &[Package::Efibootmgr];
/// The systemd-boot that CachyOS signed, from the top of the EFI system partition. The
/// kernel module puts it there with the signed kernel.
pub(crate) const SIGNED_LOADER: &str = "EFI/cachyos-eac/systemd-bootx64.efi";
/// The systemd-boot of the systemd package, from the top of the EFI system partition.
const LOADER: &str = "EFI/systemd/systemd-bootx64.efi";
/// Where the systemd package keeps systemd-boot.
pub(crate) const LOADER_SOURCE: &str = "/usr/lib/systemd/boot/efi/systemd-bootx64.efi";
/// Copies a newer systemd-boot from the systemd package to the EFI system partition.
const UPDATE_SERVICE: &str = "systemd-boot-update.service";
const OWN_FOLDERS: [&str; 2] = ["loader", "EFI/inayos"];
const CONFIG: &str = "loader/loader.conf";
/// Without `default`: systemd-boot would start that entry even with no tries left.
const CONFIG_TEXT: &str = "\
# Written by InayOS. The boot guard writes the entries.
timeout 0
editor no
auto-firmware no
reboot-on-error auto
";
/// A kernel or a systemd that crashes restarts the machine, which counts as a failed start.
/// Without its option, systemd stops there for good.
const RESTART_AFTER_CRASH: [&str; 2] = ["panic=15", "systemd.crash_action=reboot"];
const RESTART_UNIT: &str = "inayos-restart-failed-start.service";
/// The unit inside the initramfs.
const RESTART_IN_IMAGE: &str = "usr/lib/systemd/system/inayos-restart-failed-start.service";
/// The label of the firmware boot entry.
const LABEL: &str = "InayOS";
/// Deletes every firmware boot entry with InayOS's label, and succeeds when none is left.
const DELETE_FIRMWARE_ENTRIES: &str = r#"for number in $(sudo efibootmgr | sed -n 's/^Boot\([0-9A-Fa-f]\{4\}\)[* ] InayOS\(\t.*\)\{0,1\}$/\1/p'); do
    sudo efibootmgr --quiet --bootnum "$number" --delete-bootnum || exit
done"#;
/// efibootmgr reaches the firmware's boot entries through efivarfs, which `arch-chroot`
/// mounts inside the new system when the system around it has it.
const EFIVARS: &str = "/sys/firmware/efi/efivars";
const NO_ESP: &str = "an EFI system partition mounted at /efi";
const NO_LOADER: &str = "the systemd-boot that the InayOS installer sets up";

fn files() -> Vec<(PathBuf, &'static EmbeddedFile)> {
    BOOT_LOADER_ASSETS
        .files()
        .into_iter()
        .map(|file| (Path::new("/").join(file.path_from_root), file))
        .collect()
}

/// The systemd-boot of this machine on the EFI system partition `esp`, or `None` when the
/// module never set one up there.
pub(crate) fn installed_loader(ctx: &Context, esp: &Path) -> ModuleResult<Option<PathBuf>> {
    let config = esp.join(CONFIG);
    if !ctx.succeeds(cmd!(ctx.shell, "sudo test -f {config}"))? {
        return Ok(None);
    }
    for loader in [SIGNED_LOADER, LOADER] {
        let loader = esp.join(loader);
        if ctx.succeeds(cmd!(ctx.shell, "sudo test -f {loader}"))? {
            return Ok(Some(loader));
        }
    }
    Ok(None)
}

/// A firmware boot entry of `efibootmgr`, whose lines read `Boot0003* <label>\t<device
/// path>`, without the star for an inactive entry.
#[derive(Debug, PartialEq, Eq)]
struct FirmwareEntry<'a> {
    number: &'a str,
    label: &'a str,
    active: bool,
    /// Such as `HD(1,GPT,<partition GUID>,0x800,0x32000)/\EFI\systemd\systemd-bootx64.efi`.
    path: &'a str,
}

impl FirmwareEntry<'_> {
    /// The GUID of the partition that holds the file the entry starts, or `None` for an
    /// entry of something else, such as a network.
    fn partition(&self) -> Option<String> {
        let guid = self.path.split_once("HD(")?.1.split(',').nth(2)?;
        Some(guid.to_ascii_lowercase())
    }

    /// Whether the entry starts `loader`, a path from the top of the partition `partition`.
    fn starts(&self, partition: &str, loader: &str) -> bool {
        self.active
            && self.partition().as_deref() == Some(partition)
            && self
                .path
                .to_ascii_lowercase()
                .contains(&firmware_path(loader).to_ascii_lowercase())
    }
}

/// `loader`, a path from the top of a partition, as the firmware writes it.
fn firmware_path(loader: &str) -> String {
    format!("\\{}", loader.replace('/', "\\"))
}

fn firmware_entries(listing: &str) -> Vec<FirmwareEntry<'_>> {
    listing
        .lines()
        .filter_map(|line| {
            let (number, rest) = line.strip_prefix("Boot")?.split_at_checked(4)?;
            number
                .chars()
                .all(|c| c.is_ascii_hexdigit())
                .then_some(())?;
            let text = rest.strip_prefix(['*', ' '])?.strip_prefix(' ')?;
            let (label, path) = text.split_once('\t').unwrap_or((text, ""));
            Some(FirmwareEntry {
                number,
                label: label.trim_end(),
                active: rest.starts_with('*'),
                path,
            })
        })
        .collect()
}

/// Whether the partition with this GUID is on a disk of the machine. The firmware keeps the
/// entries of partitions that are gone.
fn partition_present(ctx: &Context, guid: &str) -> ModuleResult<bool> {
    ctx.succeeds(cmd!(ctx.shell, "sudo test -e /dev/disk/by-partuuid/{guid}"))
}

/// The partition mounted at `esp`: its device and its GUID.
fn esp_partition(ctx: &Context, esp: &Path) -> ModuleResult<(String, String)> {
    let sh = ctx.shell;
    let device = ctx.read(cmd!(
        sh,
        "findmnt --noheadings --output SOURCE --mountpoint {esp}"
    ))?;
    let device = device.lines().next().unwrap_or_default().trim().to_owned();
    // Read from the disk: a chroot has no udev database.
    let guid = ctx.read(cmd!(
        sh,
        "sudo blkid --probe --match-tag PART_ENTRY_UUID --output value {device}"
    ))?;
    let guid = guid.trim().to_ascii_lowercase();
    if guid.is_empty() {
        return Err(format!("could not read the partition GUID of {device}").into());
    }
    Ok((device, guid))
}

/// Whether the firmware has an entry of InayOS that starts `loader`, a file on the EFI
/// system partition mounted at `esp`.
fn has_firmware_entry(ctx: &Context, esp: &Path, loader: &Path) -> ModuleResult<bool> {
    let (_, guid) = esp_partition(ctx, esp)?;
    let loader = loader.strip_prefix(esp)?.display().to_string();
    let listing = ctx.read(cmd!(ctx.shell, "sudo efibootmgr"))?;
    Ok(firmware_entries(&listing)
        .iter()
        .any(|entry| entry.label == LABEL && entry.starts(&guid, &loader)))
}

/// Makes the firmware start `loader`, a file on the EFI system partition mounted at `esp`.
/// A missing entry comes first in the firmware's order, and is there before the entries of
/// InayOS go that start another file of this partition, or a partition that is gone. An
/// InayOS on another disk keeps its entry.
pub(crate) fn start_from(ctx: &Context, esp: &Path, loader: &Path) -> ModuleResult {
    let sh = ctx.shell;
    let (device, guid) = esp_partition(ctx, esp)?;
    let loader = loader.strip_prefix(esp)?.display().to_string();
    let listing = ctx.read(cmd!(sh, "sudo efibootmgr"))?;
    let entries = firmware_entries(&listing);
    let (right, others): (Vec<_>, Vec<_>) = entries
        .iter()
        .filter(|entry| entry.label == LABEL)
        .partition(|entry| entry.starts(&guid, &loader));
    if right.is_empty() {
        let place = ctx.read(cmd!(
            sh,
            "lsblk --noheadings --nodeps --raw --output PKNAME,PARTN {device}"
        ))?;
        let Some((disk, number)) = place.trim().split_once(' ') else {
            return Err(format!("could not read the disk and number of {device}: {place}").into());
        };
        let disk = format!("/dev/{disk}");
        let path = firmware_path(&loader);
        ctx.run(cmd!(
            sh,
            "sudo efibootmgr --quiet --create --disk {disk} --part {number} --label {LABEL} --loader {path}"
        ))?;
    }
    for entry in others {
        let elsewhere = match entry.partition() {
            Some(other) => other != guid && partition_present(ctx, &other)?,
            None => false,
        };
        if !elsewhere {
            let number = entry.number;
            ctx.run(cmd!(
                sh,
                "sudo efibootmgr --quiet --bootnum {number} --delete-bootnum"
            ))?;
        }
    }
    Ok(())
}

/// Replaces `loader` on the EFI system partition with `contents`. The new file is complete
/// on the disk before it takes the name, so the machine keeps a loader if it stops meanwhile.
pub(crate) fn replace_loader(ctx: &Context, loader: &Path, contents: &[u8]) -> ModuleResult {
    let sh = ctx.shell;
    let new = PathBuf::from(format!("{}.new", loader.display()));
    install_system_file(ctx, &new, contents, "0644")?;
    ctx.run(cmd!(sh, "sudo sync {new}"))?;
    ctx.run(cmd!(sh, "sudo mv -f {new} {loader}"))
}

/// Puts systemd-boot, its configuration and its firmware boot entry in place.
fn set_up(ctx: &Context, esp: &Path) -> ModuleResult {
    let sh = ctx.shell;
    let (mounted, filesystem) = ctx.read_unchecked(cmd!(
        sh,
        "findmnt --noheadings --output FSTYPE --mountpoint {EFIVARS}"
    ))?;
    if !mounted || filesystem != "efivarfs" {
        return Err(format!(
            "efivarfs is not mounted at {EFIVARS}, so InayOS would get no firmware boot entry"
        )
        .into());
    }
    // Its own folders, with the entries and copies that the boot guard adds to them.
    for folder in OWN_FOLDERS {
        let folder = esp.join(folder);
        if !ctx.succeeds(cmd!(sh, "sudo test -e {folder}"))? {
            ctx.created(&folder, true)?;
        }
    }
    let signed = esp.join(SIGNED_LOADER);
    let loader = if ctx.succeeds(cmd!(sh, "sudo test -f {signed}"))? {
        signed
    } else {
        let loader = esp.join(LOADER);
        // Later runs leave it to its updates and to its signature.
        if !ctx.succeeds(cmd!(sh, "sudo test -f {loader}"))? {
            let source = read_system_bytes(ctx, LOADER_SOURCE)?
                .ok_or_else(|| format!("{LOADER_SOURCE} is missing"))?;
            ctx.write_system_file(&loader, &source, "0644")?;
        }
        ctx.enable_service(UPDATE_SERVICE, ServiceScope::System)?;
        loader
    };
    ctx.write_system_file(&esp.join(CONFIG), CONFIG_TEXT.as_bytes(), "0644")?;
    if !has_firmware_entry(ctx, esp, &loader)? {
        ctx.record_undo_command(Path::new("/bin/sh"), &["-c", DELETE_FIRMWARE_ENTRIES])?;
    }
    start_from(ctx, esp, &loader)
}

/// Copies the systemd-boot of the systemd package beside the signed one that starts this
/// machine, and returns its path, or `None` when no signed one does. Not recorded, like
/// `start_from`: the removal of the signed kernel asks for both, and the machine needs them
/// after it.
pub(crate) fn put_unsigned_loader(ctx: &Context, esp: &Path) -> ModuleResult<Option<PathBuf>> {
    let sh = ctx.shell;
    if installed_loader(ctx, esp)? != Some(esp.join(SIGNED_LOADER)) {
        return Ok(None);
    }
    let loader = esp.join(LOADER);
    let folder = loader.parent().ok_or("the boot loader has no folder")?;
    let source = read_system_bytes(ctx, LOADER_SOURCE)?
        .ok_or_else(|| format!("{LOADER_SOURCE} is missing"))?;
    ctx.run(cmd!(sh, "sudo mkdir -p {folder}"))?;
    replace_loader(ctx, &loader, &source)?;
    ctx.run(cmd!(sh, "sudo systemctl enable {UPDATE_SERVICE}"))?;
    Ok(Some(loader))
}

fn options() -> Vec<String> {
    RESTART_AFTER_CRASH
        .iter()
        .map(|option| (*option).to_owned())
        .collect()
}

impl Module for BootLoader {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base"), Need::Soft(Kernel::NAME)]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: PACKAGES.to_vec(),
            settings: Vec::new(),
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        let Some(esp) = esp(ctx)? else {
            return ctx.missing_part(NO_ESP, "the start of InayOS");
        };
        ctx.on_new_system(|| {
            ctx.install_packages(PACKAGES)?;
            set_up(ctx, esp)
        })?;
        if installed_loader(ctx, esp)?.is_none() {
            return ctx.missing_part(NO_LOADER, "the start of InayOS");
        }
        ctx.install_packages(PACKAGES)?;
        set_kernel_options(ctx, &options())?;
        for (path, file) in files() {
            let path_text = path.to_str().ok_or("a boot loader path is not UTF-8")?;
            if path.starts_with("/etc/mkinitcpio.conf.d")
                && read_system_bytes(ctx, path_text)?.as_deref() != Some(file.content)
            {
                // Recorded before the drop-in, so remove rebuilds once the hook is gone.
                ctx.record_undo_command(Path::new("sudo"), &["mkinitcpio", "-P"])?;
            }
            ctx.write_system_file(&path, file.content, "0644")?;
        }
        ctx.enable_service(RESTART_UNIT, ServiceScope::System)?;
        if !images_without(ctx, RESTART_IN_IMAGE)?.is_empty() {
            ctx.run(cmd!(ctx.shell, "sudo mkinitcpio -P"))?;
        }
        Ok(())
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        let Some(esp) = esp(ctx)? else {
            return ctx.missing_part(NO_ESP, "the check of the start of InayOS");
        };
        let Some(loader) = installed_loader(ctx, esp)? else {
            return ctx.missing_part(NO_LOADER, "the check of the start of InayOS");
        };
        verify_packages(ctx, PACKAGES)?;
        let config = esp.join(CONFIG);
        let config = config
            .to_str()
            .ok_or("the boot loader's path is not UTF-8")?;
        if read_system_bytes(ctx, config)?.as_deref() != Some(CONFIG_TEXT.as_bytes()) {
            return Err(format!("{config} does not hold the InayOS settings").into());
        }
        if !has_firmware_entry(ctx, esp, &loader)? {
            return Err(format!(
                "the firmware has no \"{LABEL}\" boot entry that starts {}",
                loader.display()
            )
            .into());
        }
        let missing = missing_kernel_options(ctx, &options())?;
        if !missing.is_empty() {
            return Err(format!("the kernel options lack {}", missing.join(" ")).into());
        }
        for (path, file) in files() {
            let path = path.to_str().ok_or("a boot loader path is not UTF-8")?;
            if read_system_bytes(ctx, path)?.as_deref() != Some(file.content) {
                return Err(format!("{path} does not hold the InayOS boot loader file").into());
            }
        }
        if !ctx
            .service_state(RESTART_UNIT, ServiceScope::System)?
            .enabled
        {
            return Err(format!("{RESTART_UNIT} is not enabled").into());
        }
        let missing = images_without(ctx, RESTART_IN_IMAGE)?;
        if !missing.is_empty() {
            return Err(format!(
                "these initramfs images do not restart after a failed start: {}",
                missing.join(", ")
            )
            .into());
        }
        Ok(())
    }

    /// Refuses when nothing else on the machine could start, before anything is undone.
    fn remove(&self, ctx: &Context) -> ModuleResult {
        let Some(esp) = esp(ctx)? else {
            return Ok(());
        };
        if installed_loader(ctx, esp)?.is_none() {
            return Ok(());
        }
        let listing = ctx.read(cmd!(ctx.shell, "sudo efibootmgr"))?;
        for entry in firmware_entries(&listing) {
            if entry.label != LABEL
                && entry.active
                && entry.path.to_ascii_lowercase().contains(".efi")
                && let Some(partition) = entry.partition()
                && partition_present(ctx, &partition)?
            {
                return Ok(());
            }
        }
        Err("removing boot-loader would leave this machine with nothing to start: the firmware has no other boot entry of a disk that is there. Install another boot manager first; nothing was removed".into())
    }
}
