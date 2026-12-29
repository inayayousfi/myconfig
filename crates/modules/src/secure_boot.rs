//! Secure Boot with the machine's own keys: sbctl creates the keys, signs systemd-boot, every
//! kernel in /boot and the unified kernel image of an encrypted system, then enrolls the
//! keys with Microsoft's keys and the firmware's built-in keys while the firmware is in
//! Setup Mode. sbctl's own pacman hook signs the saved files again after each update.
//!
//! The signed kernel of CachyOS and its systemd-boot keep their only signature, because
//! anti-cheats refuse them with a second one. The certificate behind it is enrolled beside
//! the machine's keys.
//!
//! Enrolling writes into the firmware and cannot be undone, so a running system asks
//! first. In installer mode the module leaves the enrollment to the InayOS installer, which
//! enrolls once `inayos-setup install` has passed, so a failed install never leaves a firmware
//! that refuses the unsigned installer stick. On a running encrypted system, the boot guard
//! first gives the volumes a TPM slot that does not depend on the keys, so the disk still
//! opens at the next boot.
use std::path::{Path, PathBuf};

use inayos_system::signed_kernel::{SIGNED_LOADER, esp, replace_loader};
use serde::Deserialize;
use xshell::cmd;

use crate::{
    Applied, BootLoader, Context, Encryption, Footprint, Kernel, Module, ModuleResult, Need,
    Package,
    boot_loader::{LOADER_SOURCE, installed_loader},
    encryption::UKI,
    kernel::is_signed,
    support::{read_system_bytes, verify_packages},
};

pub struct SecureBoot;

impl SecureBoot {
    pub const NAME: &'static str = "secure-boot";
}

const PACKAGES: &[Package] = &[Package::Sbctl];
/// The signed kernel, which must keep its only signature.
const SIGNED_KERNEL: &str = "vmlinuz-linux-cachyos-eac";
/// The certificate behind the signed kernel, where its package puts it for sbctl's
/// `--custom` keys.
const SIGNED_KERNEL_CERTIFICATE: &str = "/var/lib/sbctl/keys/custom/db/cachyos-eac-ca.der";
/// The machine's own signing key.
const MACHINE_KEY: &str = "/var/lib/sbctl/keys/db/db.key";
/// The firmware's signature database, which lists the certificates it accepts.
const FIRMWARE_DB: &str = "/sys/firmware/efi/efivars/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f";
/// The firmware's Secure Boot state. A firmware without Secure Boot has no such variable, and
/// sbctl then refuses to run.
const SECURE_BOOT_VARIABLE: &str =
    "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
const NO_SECURE_BOOT: &str = "a firmware with Secure Boot";
/// The signed copy of the package's systemd-boot. `systemd-boot-update.service` takes it
/// instead of the package's own, for the EFI system partition and for the fallback
/// `EFI/BOOT/BOOTX64.EFI`, which it adds.
const LOADER_SIGNED: &str = "/usr/lib/systemd/boot/efi/systemd-bootx64.efi.signed";
const NO_LOADER: &str = "the systemd-boot that the InayOS installer sets up";
/// What the module needs when sbctl has no keys yet, and what it skips without it.
const NO_SETUP_MODE: &str = "a firmware in Setup Mode, or Secure Boot keys of this machine,";
const SKIPPED: &str =
    "Secure Boot (turn on Setup Mode in the firmware settings, then install again)";
/// What every build of systemd-boot holds, before its version.
const SYSTEMD_BOOT_MARK: &[u8] = b"#### LoaderInfo: systemd-boot ";
/// The question asked before the keys go into the firmware.
const ENROLL_QUESTION: &str = "Enroll this machine's Secure Boot keys into the firmware, with Microsoft's and the firmware's own keys? From the next boot on, the firmware starts only files signed with them, and InayOS cannot take them out of the firmware again.";
/// The question asked before the certificate behind the signed kernel joins the keys.
const APPEND_QUESTION: &str = "Add CachyOS's certificate to the Secure Boot keys in the firmware? The firmware refuses the signed kernel without it, and InayOS cannot take it out again.";
/// The step as installer mode shows it, deferred to the InayOS installer.
const ENROLL_STEP: &str = "enrolling the Secure Boot keys into the firmware, which the InayOS installer does once the install has passed";
/// Takes a file out of sbctl's list of files to sign again after updates. It does nothing
/// when the file is not in the list, or when sbctl is gone.
const FORGET: &str = r#"if sudo sbctl list-files --json 2>/dev/null | grep -qF "\"$1\""; then sudo sbctl remove-file "$1"; fi"#;

/// The fields of `sbctl status --json` that the module reads.
#[derive(Deserialize)]
struct Status {
    /// Whether sbctl has the machine's keys. sbctl's own answer says so as soon as its folder
    /// exists, which the certificate behind the signed kernel creates.
    #[serde(skip)]
    installed: bool,
    setup_mode: bool,
    secure_boot: bool,
}

/// One file of `sbctl list-files --json`.
#[derive(Deserialize)]
struct Saved {
    file: String,
}

/// One file of `sbctl verify --json`.
#[derive(Deserialize)]
struct Verified {
    file_name: String,
    /// 1 when signed with the machine's key, 0 when not, -1 when the file is missing.
    is_signed: i8,
}

/// A file to sign: sbctl signs `source` into `output`, which are the same path when the
/// file is signed in place.
struct Target {
    source: PathBuf,
    output: PathBuf,
}

/// The volumes of an encrypted system, which the InayOS installer writes.
const CRYPTTAB: &str = "/etc/crypttab.initramfs";
/// The boot guard, which adds the TPM slot that survives a change of the keys.
const GUARD: &str = crate::boot_guard::GUARD;
const BEFORE_FIRMWARE_UPDATE: &str = crate::boot_guard::BEFORE_FIRMWARE_UPDATE;

/// The firmware's built-in signature database. Some firmware, OVMF among them, has none, and
/// `sbctl enroll-keys --firmware-builtin` then fails.
const FIRMWARE_DEFAULT_DB: &str =
    "/sys/firmware/efi/efivars/dbDefault-8be4df61-93ca-11d2-aa0d-00e098032b8c";

fn status(ctx: &Context) -> ModuleResult<Status> {
    let json = ctx.read(cmd!(ctx.shell, "sudo sbctl status --json"))?;
    let mut status: Status = serde_json::from_str(&json)
        .map_err(|error| format!("could not read `sbctl status --json`: {error}: {json}"))?;
    status.installed = ctx.succeeds(cmd!(ctx.shell, "sudo test -f {MACHINE_KEY}"))?;
    Ok(status)
}

/// The sources of the files that sbctl signs again after updates. It is empty before
/// sbctl has keys, when `list-files` fails.
fn saved_files(ctx: &Context) -> ModuleResult<Vec<String>> {
    let (listed, json) = ctx.read_unchecked(cmd!(ctx.shell, "sudo sbctl list-files --json"))?;
    if !listed {
        return Ok(Vec::new());
    }
    let saved: Vec<Saved> = serde_json::from_str(&json)
        .map_err(|error| format!("could not read `sbctl list-files --json`: {error}"))?;
    Ok(saved.into_iter().map(|saved| saved.file).collect())
}

/// Every file that starts the machine and that its own keys sign: systemd-boot, signed beside
/// the package's copy so an update of it is signed again, the unified kernel image, and the
/// kernels in /boot, signed in place.
fn targets(ctx: &Context, loader: &Path) -> ModuleResult<Vec<Target>> {
    let sh = ctx.shell;
    let in_place = |path: PathBuf| Target {
        source: path.clone(),
        output: path,
    };
    let mut targets = Vec::new();
    if !loader.ends_with(SIGNED_LOADER) {
        targets.push(Target {
            source: LOADER_SOURCE.into(),
            output: LOADER_SIGNED.into(),
        });
    }
    // sbctl's mkinitcpio hook signs the unified kernel image again each time mkinitcpio
    // builds it.
    if ctx.succeeds(cmd!(sh, "sudo test -f {UKI}"))? {
        targets.push(in_place(UKI.into()));
    }
    let kernels = ctx.read(cmd!(
        sh,
        "sudo find /boot/ -maxdepth 1 -type f -name vmlinuz-* -printf %f\\n"
    ))?;
    let mut kernels: Vec<&str> = kernels.lines().collect();
    kernels.sort();
    if kernels.is_empty() {
        return Err("/boot holds no kernel to sign".into());
    }
    kernels.retain(|kernel| *kernel != SIGNED_KERNEL);
    targets.extend(
        kernels
            .iter()
            .map(|kernel| in_place(Path::new("/boot").join(kernel))),
    );
    Ok(targets)
}

/// This machine's systemd-boot on the EFI system partition.
fn loader(ctx: &Context) -> ModuleResult<Option<PathBuf>> {
    match esp(ctx)? {
        Some(esp) => installed_loader(ctx, esp),
        None => Ok(None),
    }
}

/// Whether the firmware accepts the certificate behind the signed kernel. Its signature
/// database holds each certificate as it is in its file.
fn certificate_enrolled(ctx: &Context) -> ModuleResult<bool> {
    let certificate = read_system_bytes(ctx, SIGNED_KERNEL_CERTIFICATE)?
        .filter(|certificate| !certificate.is_empty())
        .ok_or_else(|| format!("{SIGNED_KERNEL_CERTIFICATE} is missing"))?;
    let database = read_system_bytes(ctx, FIRMWARE_DB)?.unwrap_or_default();
    Ok(database
        .windows(certificate.len())
        .any(|part| part == certificate))
}

/// Signs each target and saves it in sbctl's list, so its pacman hook signs it again.
/// Each new entry in the list is recorded first, so remove takes it out.
fn sign(ctx: &Context, targets: &[Target], loader: &Path) -> ModuleResult {
    let saved = saved_files(ctx)?;
    for target in targets {
        let source = &target.source;
        let output = &target.output;
        if source != output && !ctx.succeeds(cmd!(ctx.shell, "sudo test -e {output}"))? {
            ctx.created(output, true)?;
        }
        let name = source.to_str().ok_or("a path to sign is not UTF-8")?;
        if !saved.iter().any(|file| file == name) {
            ctx.record_undo_command(Path::new("/bin/sh"), &["-c", FORGET, "sh", name])?;
        }
        sign_target(ctx, target)?;
    }
    place_loader(ctx, targets, loader)
}

/// Puts the signed systemd-boot of `targets`, if they have one, on the EFI system partition.
fn place_loader(ctx: &Context, targets: &[Target], loader: &Path) -> ModuleResult {
    if targets.iter().any(|target| target.source != target.output) {
        let signed = read_system_bytes(ctx, LOADER_SIGNED)?
            .ok_or_else(|| format!("{LOADER_SIGNED} is missing"))?;
        replace_loader(ctx, loader, &signed)?;
        // The copy that systemd puts where a firmware without boot entries looks. Another
        // system's loader can be there instead.
        if let Some(esp) = esp(ctx)? {
            let fallback = esp.join("EFI/BOOT/BOOTX64.EFI");
            let name = fallback
                .to_str()
                .ok_or("the boot loader's path is not UTF-8")?;
            let current = read_system_bytes(ctx, name)?.unwrap_or_default();
            if current
                .windows(SYSTEMD_BOOT_MARK.len())
                .any(|part| part == SYSTEMD_BOOT_MARK)
            {
                replace_loader(ctx, &fallback, &signed)?;
            }
        }
    }
    Ok(())
}

fn sign_target(ctx: &Context, Target { source, output }: &Target) -> ModuleResult {
    let sh = ctx.shell;
    if source != output {
        return ctx.run(cmd!(sh, "sudo sbctl sign -s -o {output} {source}"));
    }
    ctx.run(cmd!(sh, "sudo sbctl sign -s {output}"))?;
    let name = output.to_str().ok_or("a path to sign is not UTF-8")?;
    if saved_files(ctx)?.iter().any(|file| file == name) {
        return Ok(());
    }
    // sbctl does not save a file that is signed already, such as a kernel that its
    // mkinitcpio hook signed. The package's own copy of the kernel is not signed.
    let Some(package) = name.strip_prefix("/boot/vmlinuz-") else {
        return Ok(());
    };
    let name_file = ctx.read(cmd!(
        sh,
        "sudo grep -rlxF --include=pkgbase {package} /usr/lib/modules"
    ))?;
    let unsigned =
        Path::new(name_file.lines().next().unwrap_or_default()).with_file_name("vmlinuz");
    ctx.run(cmd!(sh, "sudo install -m 0644 {unsigned} {output}"))?;
    ctx.run(cmd!(sh, "sudo sbctl sign -s {output}"))
}

/// Signs what starts the machine through `loader`, when this machine has its Secure Boot
/// keys. Not recorded: the removal of the signed kernel asks for it, and the machine needs
/// the signatures after it.
pub(crate) fn sign_start(ctx: &Context, loader: &Path) -> ModuleResult {
    if ctx.find_program("sbctl").is_err() || !status(ctx)?.installed {
        return Ok(());
    }
    let targets = targets(ctx, loader)?;
    for target in &targets {
        sign_target(ctx, target)?;
    }
    place_loader(ctx, &targets, loader)?;
    verify_signed(ctx, &targets, loader)
}

/// Fails unless sbctl reports the machine's signature on every target, and on `loader` when
/// it comes from one.
fn verify_signed(ctx: &Context, targets: &[Target], loader: &Path) -> ModuleResult {
    let files: Vec<&Path> = targets
        .iter()
        .map(|target| {
            if target.source == target.output {
                target.output.as_path()
            } else {
                loader
            }
        })
        .collect();
    verify_files(ctx, &files)
}

/// Copies the signed kernels to where systemd-boot starts them, and fails unless the one of
/// this system is signed there. The boot guard makes the copies.
fn sign_started_kernel(ctx: &Context, esp: &Path) -> ModuleResult {
    let sh = ctx.shell;
    if !ctx.succeeds(cmd!(sh, "sudo test -x {GUARD}"))? {
        return Err(format!("{GUARD} is missing, and without it systemd-boot would start a kernel that is not signed; install the boot-guard module first").into());
    }
    ctx.run(cmd!(sh, "sudo {GUARD} check-update"))?;
    let entries = esp.join("loader/entries");
    let found = "{}";
    let started = ctx.read(cmd!(
        sh,
        "sudo find {entries} -name inayos*.conf ! -name inayos-previous.conf -exec sed -n s,^linux./,,p {found} +"
    ))?;
    let started: Vec<PathBuf> = started.lines().map(|file| esp.join(file.trim())).collect();
    if started.is_empty() {
        return Err(format!("{} has no entry that starts InayOS", entries.display()).into());
    }
    let own: Vec<&Path> = started
        .iter()
        .map(PathBuf::as_path)
        .filter(|file| !file.to_string_lossy().ends_with(SIGNED_KERNEL))
        .collect();
    verify_files(ctx, &own)
}

fn verify_files(ctx: &Context, outputs: &[&Path]) -> ModuleResult {
    let arguments = outputs;
    // Without files, sbctl would look at every file of the partition.
    if outputs.is_empty() {
        return Ok(());
    }
    let json = ctx.read(cmd!(ctx.shell, "sudo sbctl verify --json {arguments...}"))?;
    let verified: Vec<Verified> = serde_json::from_str(&json)
        .map_err(|error| format!("could not read `sbctl verify --json`: {error}: {json}"))?;
    let unsigned: Vec<String> = outputs
        .iter()
        .filter(|output| {
            !verified
                .iter()
                .any(|file| Path::new(&file.file_name) == **output && file.is_signed == 1)
        })
        .map(|output| output.display().to_string())
        .collect();
    if !unsigned.is_empty() {
        return Err(format!(
            "these boot files are not signed with this machine's Secure Boot key: {}",
            unsigned.join(", ")
        )
        .into());
    }
    Ok(())
}

impl Module for SecureBoot {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn needs(&self) -> &'static [Need] {
        &[
            Need::Hard(BootLoader::NAME),
            Need::Soft(Encryption::NAME),
            Need::Soft(Kernel::NAME),
        ]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: PACKAGES.to_vec(),
            settings: Vec::new(),
        }
    }

    /// The keys and their enrollment are not recorded: remove cannot take keys out of the
    /// firmware, and deleting the keys would leave it trusting keys that nothing holds.
    fn install(&self, ctx: &Context) -> ModuleResult {
        let sh = ctx.shell;
        let Some(loader) = loader(ctx)? else {
            return ctx.missing_part(NO_LOADER, "Secure Boot");
        };
        if !ctx.succeeds(cmd!(ctx.shell, "sudo test -e {SECURE_BOOT_VARIABLE}"))? {
            return ctx.missing_part(NO_SECURE_BOOT, "Secure Boot");
        }
        ctx.install_packages(PACKAGES)?;
        let before = status(ctx)?;
        if !before.setup_mode && !before.installed {
            return ctx.missing_part(NO_SETUP_MODE, SKIPPED);
        }
        let signed_kernel = is_signed(ctx)?;
        // Keys that are already in the firmware need only the certificate beside them.
        let append = !before.setup_mode && signed_kernel && !certificate_enrolled(ctx)?;
        let mut enroll = false;
        if before.setup_mode || append {
            let question = if append {
                APPEND_QUESTION
            } else {
                ENROLL_QUESTION
            };
            let asked = ctx.on_running_system(ENROLL_STEP, || {
                enroll = ctx.confirm(question)?;
                Ok(())
            })?;
            if asked == Applied::Now && !enroll {
                return ctx.record_declined();
            }
        }
        ctx.record_accepted()?;
        if !before.installed {
            ctx.run(cmd!(sh, "sudo sbctl create-keys"))?;
        }
        let targets = targets(ctx, &loader)?;
        sign(ctx, &targets, &loader)?;
        verify_signed(ctx, &targets, &loader)?;
        // Last, because the firmware keeps the keys: from the next boot on it starts only
        // files signed with them, and every boot file is signed by now.
        if enroll {
            // New keys change the Secure Boot state that the TPM checks before it opens
            // an encrypted disk.
            if ctx.succeeds(cmd!(sh, "sudo test -e {CRYPTTAB}"))? {
                if !ctx.succeeds(cmd!(sh, "sudo test -x {BEFORE_FIRMWARE_UPDATE}"))? {
                    return Err(format!("{BEFORE_FIRMWARE_UPDATE} is missing, and without its TPM slot the encrypted disk would ask for the recovery key after the keys change; install the boot-guard module first").into());
                }
                ctx.run(cmd!(sh, "sudo {BEFORE_FIRMWARE_UPDATE}"))?;
            } else {
                let esp = esp(ctx)?.ok_or(NO_LOADER)?;
                sign_started_kernel(ctx, esp)?;
            }
            let mut arguments = Vec::new();
            if append {
                arguments.extend(["--append", "--partial", "db", "--ignore-immutable"]);
            } else {
                arguments.push("--microsoft");
                if ctx.succeeds(cmd!(sh, "sudo test -e {FIRMWARE_DEFAULT_DB}"))? {
                    arguments.push("--firmware-builtin");
                }
            }
            if signed_kernel {
                arguments.push("--custom");
            }
            ctx.run(cmd!(sh, "sudo sbctl enroll-keys {arguments...}"))?;
        }
        Ok(())
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        if ctx.declined() {
            return Ok(());
        }
        let Some(loader) = loader(ctx)? else {
            return ctx.missing_part(NO_LOADER, "the Secure Boot check");
        };
        if !ctx.succeeds(cmd!(ctx.shell, "sudo test -e {SECURE_BOOT_VARIABLE}"))? {
            return ctx.missing_part(NO_SECURE_BOOT, "the Secure Boot check");
        }
        verify_packages(ctx, PACKAGES)?;
        let status = status(ctx)?;
        if !status.installed && !status.setup_mode {
            return ctx.missing_part(NO_SETUP_MODE, "the Secure Boot check");
        }
        if !status.installed {
            return Err("sbctl has no Secure Boot keys".into());
        }
        verify_signed(ctx, &targets(ctx, &loader)?, &loader)?;
        // In installer mode the InayOS installer enrolls after this check, and checks the
        // firmware itself.
        if status.setup_mode {
            let _ = ctx.on_running_system("checking that the firmware holds the keys", || {
                Err("the firmware is still in Setup Mode, so it holds no Secure Boot keys".into())
            })?;
        } else if is_signed(ctx)? && !certificate_enrolled(ctx)? {
            return Err(
                "the firmware does not hold CachyOS's certificate, so it refuses the signed kernel"
                    .into(),
            );
        }
        Ok(())
    }

    /// Refuses while Secure Boot is on: without sbctl and its list, the next kernel
    /// update would leave an unsigned kernel that the firmware refuses to start.
    fn remove(&self, ctx: &Context) -> ModuleResult {
        if ctx.find_program("sbctl").is_err() {
            return Ok(());
        }
        if status(ctx)?.secure_boot {
            return Err("removing secure-boot while Secure Boot is on would leave the next kernel update unsigned, and the machine would not start it. Turn off Secure Boot in the firmware settings first; nothing was removed".into());
        }
        Ok(())
    }
}
