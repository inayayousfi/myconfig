//! The kernel that the machine starts every day. Arch's `linux` comes with the system, so
//! this module is only for another choice.
//!
//! `CachyosSigned` is the kernel that CachyOS signs for the anti-cheats of games: with
//! Secure Boot on, a game can prove through the TPM that this exact kernel started. The
//! chain holds only when CachyOS's signature is the only one on the kernel and on the
//! systemd-boot before it, so nothing here signs them again. The kernel refuses to
//! hibernate.
//!
//! Only an installer-mode run puts it in place. A running system keeps the kernel it has.
//!
//! Only these packages come from CachyOS. Its repository comes last in `pacman.conf` and
//! gives no system update, so every other package stays Arch's, and `inayos update` updates
//! these. The package of the signed systemd-boot needs one exact version of systemd, which
//! Arch does not always have, so the module takes only the signed file out of it.
use std::path::{Path, PathBuf};

use embedded_dotfiles::KERNEL_ASSETS;
use xshell::cmd;

use crate::{
    Context, Footprint, Module, ModuleResult, Need, Package, Update,
    boot_config::{esp, missing_kernel_options, set_kernel_options},
    boot_loader::{SIGNED_LOADER, put_unsigned_loader, replace_loader, start_from},
    encryption::encrypted_root,
    pacman_key::{keys_missing, trust_key},
    secure_boot::sign_start,
    support::{
        edit_system_file, read_system_bytes, read_system_file, verify_absent, verify_packages,
    },
};

pub enum Kernel {
    CachyosSigned,
}

impl Kernel {
    pub const NAME: &'static str = "kernel";
}

const PACKAGES: &[Package] = &[Package::LinuxCachyosEac, Package::CachyosEacSigningKey];
const REPLACED: &[Package] = &[Package::Linux];
/// What `inayos update` updates besides `NVIDIA_DRIVER`.
const UPDATED: [&str; 2] = ["linux-cachyos-eac", "cachyos-eac-signing-key"];
/// The NVIDIA driver for the signed kernel. Its module needs the exact version of
/// `nvidia-utils` that CachyOS ships, so the three come from CachyOS together.
pub(crate) const NVIDIA_DRIVER: [&str; 3] = [
    "linux-cachyos-eac-nvidia-open",
    "nvidia-utils",
    "lib32-nvidia-utils",
];
/// The name of CachyOS's repository in pacman.
pub(crate) const REPOSITORY_NAME: &str = "cachyos";
/// The fingerprint of CachyOS's package key, which `KERNEL_ASSETS` holds.
const KEY: &str = "882DCFE48E2051D48E2562ABF3B607488DB35A47";
const PACMAN_CONF: &str = "/etc/pacman.conf";
const REPOSITORY_CONFIG: &str = "/etc/pacman.d/inayos-cachyos.conf";
const INCLUDE: &str = "Include = /etc/pacman.d/inayos-cachyos.conf";
/// Without `Upgrade` in `Usage`, `pacman -Syu` takes nothing from the repository. A newer
/// `nvidia-utils` from Arch would not fit the module, and `pacman -Syu` would then stop.
const REPOSITORY: &str = "\
# CachyOS's repository, written by the kernel module of InayOS for the signed kernel.
# The NVIDIA driver of that kernel comes from CachyOS: `inayos update` updates it.
[options]
IgnorePkg = nvidia-utils lib32-nvidia-utils

[cachyos]
SigLevel = Required DatabaseOptional
Usage = Sync Search Install
Server = https://cdn77.cachyos.org/repo/$arch/$repo
Server = https://mirror.cachyos.org/repo/$arch/$repo
";
const LOADER_PACKAGE: &str = "cachyos/systemd-boot-cachyos-signed";
/// The signed systemd-boot inside its package.
const LOADER_IN_PACKAGE: &str = "usr/lib/systemd/boot/efi/systemd-bootx64.efi.signed";
const PACKAGE_CACHE: &str = "/var/cache/pacman/pkg";
/// An encrypted system starts from a unified kernel image that the machine signs itself.
const ENCRYPTED: &str = "a system without encryption";
/// The choice is made once, in the InayOS installer.
const NOT_CHOSEN: &str = "a system installed with the Gaming choice of the InayOS installer";
const NO_ESP: &str = "an EFI system partition mounted at /efi";

/// What the anti-cheats ask of the kernel, from CachyOS's `eac-setup`. Intel's IOMMU stays off
/// without its option, which other processors ignore.
const OPTIONS: [&str; 6] = [
    "lockdown=integrity",
    "lsm=landlock,lockdown,yama,integrity,bpf",
    "iommu.passthrough=0",
    "intel_iommu=on",
    "module.sig_enforce=1",
    "sysctl.kernel.kexec_load_disabled=1",
];

/// Has the boot guard write the entries again for the kernel and options that are left.
const WRITE_ENTRIES: &str =
    "if [ -x /usr/bin/inayos-guard ]; then sudo /usr/bin/inayos-guard check-update; fi";

/// Whether this system starts the signed kernel.
pub(crate) fn is_signed(ctx: &Context) -> ModuleResult<bool> {
    let spec = ctx.spec(Package::LinuxCachyosEac)?;
    ctx.packages().installed(ctx, spec)
}

fn options() -> Vec<String> {
    OPTIONS.iter().map(|option| (*option).to_owned()).collect()
}

/// `conf` with the include line at its end, after every other repository.
fn with_include(conf: &str) -> String {
    if conf.lines().any(|line| line.trim() == INCLUDE) {
        return conf.to_owned();
    }
    format!(
        "{}\n\n# The signed kernel, added by the kernel module of InayOS. It stays last.\n{INCLUDE}\n",
        conf.trim_end()
    )
}

/// Downloads the package of the signed systemd-boot without installing it, checks who
/// signed it, and returns the signed file.
fn signed_loader(ctx: &Context) -> ModuleResult<Vec<u8>> {
    let sh = ctx.shell;
    ctx.run(cmd!(
        sh,
        "sudo pacman -Sddw --noconfirm --noprogressbar {LOADER_PACKAGE}"
    ))?;
    let file = ctx.read(cmd!(sh, "pacman -Sddp --print-format %f {LOADER_PACKAGE}"))?;
    let package = Path::new(PACKAGE_CACHE).join(file.trim());
    let signature = PathBuf::from(format!("{}.sig", package.display()));
    ctx.run(cmd!(sh, "sudo pacman-key --verify {signature} {package}"))?;
    let loader = ctx.read_bytes(cmd!(sh, "sudo bsdtar -xOf {package} {LOADER_IN_PACKAGE}"))?;
    if !loader.starts_with(b"MZ") {
        return Err(format!("{} holds no systemd-boot", package.display()).into());
    }
    Ok(loader)
}

fn update(ctx: &Context) -> ModuleResult {
    let sh = ctx.shell;
    let mut targets = Vec::new();
    for name in UPDATED.into_iter().chain(NVIDIA_DRIVER) {
        if ctx.succeeds(cmd!(sh, "pacman -Qq {name}"))? {
            targets.push(format!("{REPOSITORY_NAME}/{name}"));
        }
    }
    ctx.run(cmd!(sh, "sudo pacman -S --needed --noconfirm {targets...}"))?;
    let Some(esp) = esp(ctx)? else {
        return Err(format!("{NO_ESP} was not found").into());
    };
    let path = esp.join(SIGNED_LOADER);
    let loader = signed_loader(ctx)?;
    let shown = path.to_str().ok_or("the boot loader's path is not UTF-8")?;
    if read_system_bytes(ctx, shown)?.as_deref() == Some(loader.as_slice()) {
        return Ok(());
    }
    replace_loader(ctx, &path, &loader)
}

/// Installs the signed kernel from CachyOS's repository.
fn install_kernel(ctx: &Context) -> ModuleResult {
    let signed = is_signed(ctx)?;
    if !signed {
        // Recorded first, so remove runs it last, once the signed files are gone.
        ctx.record_undo_command(Path::new("/bin/sh"), &["-c", WRITE_ENTRIES])?;
    }
    // Trusted before pacman reads the repository, whose packages it would refuse.
    trust_key(ctx, KERNEL_ASSETS.cachyos_gpg.content, &[KEY.to_owned()])?;
    ctx.write_system_file(Path::new(REPOSITORY_CONFIG), REPOSITORY.as_bytes(), "0644")?;
    if edit_system_file(ctx, PACMAN_CONF, with_include)?.is_none() {
        return Err(format!("{PACMAN_CONF} is missing").into());
    }
    if !signed {
        // pacman knows the packages of a repository only once it read its database.
        ctx.packages().refresh(ctx)?;
    }
    ctx.install_packages(PACKAGES)
}

impl Module for Kernel {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base")]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: PACKAGES.to_vec(),
            settings: Vec::new(),
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        if encrypted_root(ctx)? {
            return ctx.missing_part(ENCRYPTED, "the signed kernel");
        }
        let Some(esp) = esp(ctx)? else {
            return ctx.missing_part(NO_ESP, "the signed kernel");
        };
        ctx.on_new_system(|| install_kernel(ctx))?;
        if !is_signed(ctx)? {
            return ctx.missing_part(NOT_CHOSEN, "the signed kernel");
        }
        install_kernel(ctx)?;
        set_kernel_options(ctx, &options())?;
        let loader = esp.join(SIGNED_LOADER);
        if !ctx.succeeds(cmd!(ctx.shell, "sudo test -f {loader}"))? {
            ctx.write_system_file(&loader, &signed_loader(ctx)?, "0644")?;
        }
        // Last, so the machine always has a kernel.
        ctx.uninstall_packages(REPLACED)
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        if encrypted_root(ctx)? {
            return ctx.missing_part(ENCRYPTED, "the check of the signed kernel");
        }
        let Some(esp) = esp(ctx)? else {
            return ctx.missing_part(NO_ESP, "the check of the signed kernel");
        };
        if !is_signed(ctx)? {
            return ctx.missing_part(NOT_CHOSEN, "the check of the signed kernel");
        }
        verify_packages(ctx, PACKAGES)?;
        verify_absent(ctx, REPLACED)?;
        if read_system_file(ctx, REPOSITORY_CONFIG)?.as_deref() != Some(REPOSITORY) {
            return Err(format!("{REPOSITORY_CONFIG} does not hold CachyOS's repository").into());
        }
        let conf = read_system_file(ctx, PACMAN_CONF)?.unwrap_or_default();
        if with_include(&conf) != conf {
            return Err(format!("{PACMAN_CONF} lacks `{INCLUDE}`").into());
        }
        if keys_missing(ctx, &[KEY.to_owned()])? {
            return Err("pacman's keyring lacks CachyOS's key".into());
        }
        let loader = esp.join(SIGNED_LOADER);
        if !ctx.succeeds(cmd!(ctx.shell, "sudo test -f {loader}"))? {
            return Err(format!("{} is missing", loader.display()).into());
        }
        let missing = missing_kernel_options(ctx, &options())?;
        if !missing.is_empty() {
            return Err(format!("the kernel options lack {}", missing.join(" ")).into());
        }
        Ok(())
    }

    /// Puts Arch's kernel and systemd-boot back before the signed ones go, so the machine
    /// always has a start. The signed kernel itself stays while it runs.
    fn remove(&self, ctx: &Context) -> ModuleResult {
        let driver = NVIDIA_DRIVER[0];
        if ctx.succeeds(cmd!(ctx.shell, "pacman -Qq {driver}"))? {
            return Err(format!("{driver} works only with the signed kernel, and would block the updates of the system without it. Run `inayos remove kernel drivers`, then `inayos install drivers`; nothing was removed").into());
        }
        let manager = ctx.packages();
        for (_, spec) in ctx.specs(REPLACED)? {
            if !manager.installed(ctx, spec)? {
                manager.install(ctx, &[spec])?;
            }
        }
        let Some(esp) = esp(ctx)? else {
            return Ok(());
        };
        if let Some(loader) = put_unsigned_loader(ctx, esp)? {
            sign_start(ctx, &loader)?;
            start_from(ctx, esp, &loader)?;
        }
        Ok(())
    }

    fn updates(&self, ctx: &Context) -> ModuleResult<Vec<Update>> {
        if !is_signed(ctx)? || read_system_file(ctx, REPOSITORY_CONFIG)?.is_none() {
            return Ok(Vec::new());
        }
        Ok(vec![Update {
            name: "signed kernel",
            run: update,
        }])
    }
}
