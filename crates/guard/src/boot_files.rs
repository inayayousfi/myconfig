//! What starts InayOS on this machine: systemd-boot on the EFI system partition, and each
//! kernel in /boot with its boot image. systemd-boot reads only the EFI system partition,
//! so the guard keeps copies of the kernels and boot images there.
//!
//! A copy's name holds a part of its SHA-256 sum. A changed file is a new copy, so an entry
//! always names a kernel and a boot image that belong together, even when the power goes
//! out between two writes.
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::{Error, system::System};

/// The mount points where the EFI system partition can be.
pub const ESP_MOUNTS: [&str; 3] = ["/efi", "/boot/efi", "/boot"];
pub const BOOT: &str = "/boot";
/// systemd-boot's configuration, from the top of the EFI system partition.
const LOADER_CONFIG: &str = "loader/loader.conf";
/// The systemd-boot that CachyOS signed, which starts its signed kernel, and the one from
/// the systemd package. Only one of them is installed.
const LOADERS: [&str; 2] = [
    "EFI/cachyos-eac/systemd-bootx64.efi",
    "EFI/systemd/systemd-bootx64.efi",
];
/// The kernels that CachyOS signed and Arch's, in the order of `LOADERS`.
const KERNELS: [&str; 2] = ["vmlinuz-linux-cachyos-eac", "vmlinuz-linux"];
/// The guard's copies, from the top of the EFI system partition.
const COPIES: &str = "EFI/inayos/boot";

/// A kernel in /boot, and the boot image it starts with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kernel {
    /// The kernel's file name, such as `vmlinuz-linux`.
    pub file: String,
    pub image: PathBuf,
    pub initramfs: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootFiles {
    /// Where the EFI system partition is mounted.
    pub esp: PathBuf,
    /// The systemd-boot that the firmware starts, or None when it is missing.
    pub loader: Option<PathBuf>,
    /// The kernel of the normal entry, or None when /boot holds none.
    pub kernel: Option<Kernel>,
}

/// The name of the boot image that belongs to the kernel `file`.
pub fn initramfs_name(file: &str) -> String {
    format!(
        "initramfs-{}.img",
        file.strip_prefix("vmlinuz-").unwrap_or(file)
    )
}

/// The kernel to start among `names`, the files of a /boot folder: the one that belongs to
/// the systemd-boot of this machine, or another when it is the only one. A machine can hold
/// both kernels, because the running one is never uninstalled.
pub fn preferred_kernel<'a>(system: &dyn System, names: &'a [String]) -> Option<&'a String> {
    let own = KERNELS.iter().zip(LOADERS).find_map(|(kernel, loader)| {
        ESP_MOUNTS
            .iter()
            .any(|esp| system.exists(&Path::new(esp).join(loader)))
            .then_some(kernel)
    });
    own.into_iter()
        .chain(&KERNELS)
        .find_map(|kernel| names.iter().find(|name| name == kernel))
        .or_else(|| names.iter().find(|name| name.starts_with("vmlinuz-")))
}

pub fn find(system: &dyn System) -> Result<BootFiles, Error> {
    let esp = ESP_MOUNTS
        .iter()
        .map(PathBuf::from)
        .find(|esp| system.exists(&esp.join(LOADER_CONFIG)))
        .ok_or(Error::NoLoader)?;
    let boot = Path::new(BOOT);
    let names = system.list(boot).map_err(|source| Error::Read {
        path: boot.to_owned(),
        source,
    })?;
    Ok(BootFiles {
        loader: LOADERS
            .iter()
            .map(|loader| esp.join(loader))
            .find(|loader| system.exists(loader)),
        kernel: preferred_kernel(system, &names).map(|file| Kernel {
            file: file.clone(),
            image: boot.join(file),
            initramfs: boot.join(initramfs_name(file)),
        }),
        esp,
    })
}

/// The SHA-256 sum of `contents`, shortened to the length that tells the copies apart.
pub fn short_sum(contents: &[u8]) -> String {
    Sha256::digest(contents)[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Copies `source` to the EFI system partition `esp`, and returns the copy's path from the
/// top of the partition. A copy that is there and intact stays. Returns the failure in
/// plain words.
pub fn copy(system: &dyn System, esp: &Path, source: &Path) -> Result<PathBuf, String> {
    let shown = source.display();
    let contents = system
        .read(source)
        .map_err(|error| format!("{shown} cannot be read: {error}"))?;
    let name = source.file_name().unwrap_or_default().to_string_lossy();
    let copy = Path::new(COPIES).join(format!("{}-{name}", short_sum(&contents)));
    let target = esp.join(&copy);
    if system.read(&target).is_ok_and(|there| there == contents) {
        return Ok(copy);
    }
    system
        .create_dir_all(&esp.join(COPIES))
        .and_then(|()| system.write_atomic(&target, &contents, 0o644))
        .map_err(|error| {
            // A full partition leaves a part of the file behind.
            let _ = system.remove_file(&target.with_file_name(format!(
                ".{}.new",
                target.file_name().unwrap_or_default().to_string_lossy()
            )));
            format!("{shown} cannot be copied to {}: {error}", esp.display())
        })?;
    Ok(copy)
}

/// Removes the copies that are not in `used`, paths from the top of the partition.
pub fn remove_unused(system: &dyn System, esp: &Path, used: &[PathBuf]) {
    for name in system.list(&esp.join(COPIES)).unwrap_or_default() {
        let copy = Path::new(COPIES).join(name);
        if !used.contains(&copy) {
            // A copy that stays only takes room, and the next check tries again.
            let _ = system.remove_file(&esp.join(copy));
        }
    }
}

/// The value of the kernel option `name` in `options`, such as `UUID=1234` for `root`.
pub fn option_value<'a>(options: &'a str, name: &str) -> Option<&'a str> {
    options
        .split_whitespace()
        .find_map(|option| option.strip_prefix(name)?.strip_prefix('='))
}
