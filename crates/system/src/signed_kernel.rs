//! The kernel that CachyOS signs, as `inayos-setup` installs it and `inayos-update` updates
//! it: the names of its packages, and its signed systemd-boot on the EFI system partition.
use std::path::{Path, PathBuf};

use xshell::cmd;

use crate::{System, SystemResult, install_system_file};

/// The systemd-boot that CachyOS signed, from the top of the EFI system partition. The
/// kernel module puts it there with the signed kernel.
pub const SIGNED_LOADER: &str = "EFI/cachyos-eac/systemd-bootx64.efi";
/// What `inayos-update` updates besides `NVIDIA_DRIVER`.
pub const UPDATED: [&str; 2] = ["linux-cachyos-eac", "cachyos-eac-signing-key"];
/// The NVIDIA driver for the signed kernel. Its module needs the exact version of
/// `nvidia-utils` that CachyOS ships, so the three come from CachyOS together.
pub const NVIDIA_DRIVER: [&str; 3] = [
    "linux-cachyos-eac-nvidia-open",
    "nvidia-utils",
    "lib32-nvidia-utils",
];
/// The name of CachyOS's repository in pacman.
pub const REPOSITORY_NAME: &str = "cachyos";
pub const REPOSITORY_CONFIG: &str = "/etc/pacman.d/inayos-cachyos.conf";
pub const NO_ESP: &str = "an EFI system partition mounted at /efi";
const LOADER_PACKAGE: &str = "cachyos/systemd-boot-cachyos-signed";
/// The signed systemd-boot inside its package.
const LOADER_IN_PACKAGE: &str = "usr/lib/systemd/boot/efi/systemd-bootx64.efi.signed";
const PACKAGE_CACHE: &str = "/var/cache/pacman/pkg";

/// Where the InayOS installer mounts the EFI system partition.
const ESP: &str = "/efi";

/// The mount point of the EFI system partition, or `None` when it is not mounted there.
pub fn esp(system: &System) -> SystemResult<Option<&'static Path>> {
    let (mounted, filesystem) = system.read_unchecked(cmd!(
        system.shell,
        "findmnt --noheadings --output FSTYPE --mountpoint {ESP}"
    ))?;
    // The partition can be mounted twice at the same place inside `arch-chroot`, so findmnt
    // can list one line per mount.
    let fat = filesystem.lines().any(|line| line.trim() == "vfat");
    Ok((mounted && fat).then_some(Path::new(ESP)))
}

/// Downloads the package of the signed systemd-boot without installing it, checks who
/// signed it, and returns the signed file.
pub fn signed_loader(system: &System) -> SystemResult<Vec<u8>> {
    let sh = system.shell;
    system.run(cmd!(
        sh,
        "sudo pacman -Sddw --noconfirm --noprogressbar {LOADER_PACKAGE}"
    ))?;
    let file = system.read(cmd!(sh, "pacman -Sddp --print-format %f {LOADER_PACKAGE}"))?;
    let package = Path::new(PACKAGE_CACHE).join(file.trim());
    let signature = PathBuf::from(format!("{}.sig", package.display()));
    system.run(cmd!(sh, "sudo pacman-key --verify {signature} {package}"))?;
    let loader = system.read_bytes(cmd!(sh, "sudo bsdtar -xOf {package} {LOADER_IN_PACKAGE}"))?;
    if !loader.starts_with(b"MZ") {
        return Err(format!("{} holds no systemd-boot", package.display()).into());
    }
    Ok(loader)
}

/// Replaces `loader` on the EFI system partition with `contents`. The new file is complete
/// on the disk before it takes the name, so the machine keeps a loader if it stops meanwhile.
pub fn replace_loader(system: &System, loader: &Path, contents: &[u8]) -> SystemResult {
    let sh = system.shell;
    let new = PathBuf::from(format!("{}.new", loader.display()));
    install_system_file(system, &new, contents, "0644")?;
    system.run(cmd!(sh, "sudo sync {new}"))?;
    system.run(cmd!(sh, "sudo mv -f {new} {loader}"))
}
