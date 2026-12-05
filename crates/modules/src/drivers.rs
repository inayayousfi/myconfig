//! Drivers: the packages that this machine's hardware needs, found from what the kernel saw,
//! with no list of machines or devices.
//!
//! - Firmware: the kernel logs the path of each firmware file it loads when the option
//!   `firmware_class.dyndbg=+p` is on, as the InayOS USB stick boots, and always logs the
//!   name of a firmware file that a driver asked for and did not find. The package that holds
//!   each loaded file, from `pacman -Qo`, and each missing one, from `pacman -F`, is needed.
//! - Software that no driver loads: a short table of rules by kind of hardware, such as the
//!   Vulkan driver of the graphics driver in use, in `rules`.
//!
//! It reads the kernel log from the journal of the current boot, or from `dmesg` when the
//! journal has none of it, as inside the installer's `arch-chroot`, where the kernel is the
//! USB stick's.
use xshell::cmd;

use crate::{
    Context, Footprint, Module, ModuleResult, Need, ServiceScope, context::named_spec,
    support::read_system_file,
};

pub struct Drivers;

impl Drivers {
    pub const NAME: &'static str = "drivers";
}

/// The start of the kernel's debug line for each firmware file it loads.
const LOADED: &str = "Loading firmware from ";
/// The kernel's line for a firmware file that a driver asked for and did not find.
const MISSING_START: &str = "Direct firmware load for ";
const MISSING_END: &str = " failed with error ";
/// The firmware folder as packages hold it, without the leading slash.
const FIRMWARE: &str = "usr/lib/firmware/";
/// The compressed forms of a firmware file that packages ship and the kernel reads.
const COMPRESSIONS: [&str; 3] = ["", ".zst", ".xz"];
const BLUETOOTH_SERVICE: &str = "bluetooth.service";

/// What the kernel and the hardware show, from which the needed packages follow.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Machine {
    /// `vendor_id` of `/proc/cpuinfo`.
    pub cpu_vendor: String,
    /// The drivers bound to a PCI device, such as `amdgpu`.
    pub pci_drivers: Vec<String>,
    pub bluetooth: bool,
    pub battery: bool,
    /// Whether the firmware lists updatable parts in its EFI System Resource Table, which
    /// fwupd can update.
    pub firmware_updates: bool,
}

/// A needed package and why.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Needed {
    pub package: String,
    pub reason: String,
}

/// What the machine needs.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub packages: Vec<Needed>,
    pub bluetooth: bool,
    /// Firmware files that a driver did not find and that no package holds.
    pub unresolved: Vec<String>,
}

impl Plan {
    fn add(&mut self, package: &str, reason: String) {
        if !self.packages.iter().any(|needed| needed.package == package) {
            self.packages.push(Needed {
                package: package.to_owned(),
                reason,
            });
        }
    }

    fn names(&self) -> Vec<String> {
        self.packages
            .iter()
            .map(|needed| needed.package.clone())
            .collect()
    }
}

/// The paths of the firmware files that the kernel log shows loaded, as packages hold them,
/// such as `usr/lib/firmware/mediatek/mt7925/WIFI_RAM_CODE_MT7925_1_1.bin.zst`.
pub(crate) fn loaded_firmware(log: &str) -> Vec<String> {
    let mut paths: Vec<String> = log
        .lines()
        .filter_map(|line| {
            let path = line.split_once(LOADED)?.1.trim();
            let relative = path.split_once("/firmware/")?.1;
            Some(format!("{FIRMWARE}{relative}"))
        })
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

/// The names of the firmware files that a driver asked for and did not find, relative to
/// the firmware folder.
pub(crate) fn missing_firmware(log: &str) -> Vec<String> {
    let mut names: Vec<String> = log
        .lines()
        .filter_map(|line| {
            let rest = line.split_once(MISSING_START)?.1;
            Some(rest.split_once(MISSING_END)?.0.trim().to_owned())
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The packages that no driver loads, by kind of hardware.
pub(crate) fn rules(machine: &Machine) -> Vec<(&'static str, String)> {
    let mut packages = Vec::new();
    match machine.cpu_vendor.as_str() {
        "AuthenticAMD" => packages.push(("amd-ucode", "AMD processor".to_owned())),
        "GenuineIntel" => packages.push(("intel-ucode", "Intel processor".to_owned())),
        _ => {}
    }
    for driver in &machine.pci_drivers {
        let vulkan: &[&'static str] = match driver.as_str() {
            "amdgpu" => &["vulkan-radeon"],
            "i915" | "xe" => &["vulkan-intel", "intel-media-driver"],
            _ => &[],
        };
        for package in vulkan {
            packages.push((*package, format!("graphics driver {driver}")));
        }
    }
    if machine.bluetooth {
        packages.push(("bluez", "Bluetooth controller".to_owned()));
    }
    if machine.battery {
        packages.push((
            "power-profiles-daemon",
            "battery, for the power modes".to_owned(),
        ));
    }
    if machine.firmware_updates {
        packages.push(("fwupd", "updatable firmware".to_owned()));
    }
    packages
}

/// The lines of `find` output, without the ones that name a missing folder.
fn found(ctx: &Context, folder: &str, arguments: &[&str]) -> ModuleResult<Vec<String>> {
    let (_, text) = ctx.read_unchecked(cmd!(ctx.shell, "sudo find {folder} {arguments...}"))?;
    Ok(text.lines().map(str::to_owned).collect())
}

fn read_machine(ctx: &Context) -> ModuleResult<Machine> {
    let sh = ctx.shell;
    let cpuinfo = read_system_file(ctx, "/proc/cpuinfo")?.unwrap_or_default();
    let cpu_vendor = cpuinfo
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == "vendor_id").then(|| value.trim().to_owned())
        })
        .unwrap_or_default();
    // Each bound device is a link named after its address in its driver's folder.
    let mut pci_drivers: Vec<String> = found(
        ctx,
        "/sys/bus/pci/drivers",
        &["-mindepth", "2", "-maxdepth", "2", "-name", "0000:*"],
    )?
    .iter()
    .filter_map(|path| path.rsplit('/').nth(1).map(str::to_owned))
    .collect();
    pci_drivers.sort();
    pci_drivers.dedup();
    let bluetooth = !found(
        ctx,
        "/sys/class/bluetooth/",
        &["-mindepth", "1", "-maxdepth", "1", "-name", "hci*"],
    )?
    .is_empty();
    let mut battery = false;
    for path in found(
        ctx,
        "/sys/class/power_supply/",
        &["-mindepth", "1", "-maxdepth", "1"],
    )? {
        let kind = format!("{path}/type");
        let (_, text) = ctx.read_unchecked(cmd!(sh, "sudo cat {kind}"))?;
        battery |= text.trim() == "Battery";
    }
    let firmware_updates = !found(
        ctx,
        "/sys/firmware/efi/esrt/entries/",
        &["-mindepth", "1", "-maxdepth", "1"],
    )?
    .is_empty();
    Ok(Machine {
        cpu_vendor,
        pci_drivers,
        bluetooth,
        battery,
        firmware_updates,
    })
}

/// The kernel log of the current boot.
fn kernel_log(ctx: &Context) -> ModuleResult<String> {
    let sh = ctx.shell;
    let (_, journal) = ctx.read_unchecked(cmd!(
        sh,
        "sudo journalctl --dmesg --boot --output=cat --no-pager --quiet"
    ))?;
    if !journal.trim().is_empty() {
        return Ok(journal);
    }
    ctx.read(cmd!(sh, "sudo dmesg"))
}

/// The package that holds the installed file `path`, without its leading slash.
fn owner(ctx: &Context, path: &str) -> ModuleResult<Option<String>> {
    let absolute = format!("/{path}");
    let (owned, text) = ctx.read_unchecked(cmd!(ctx.shell, "pacman -Qqo {absolute}"))?;
    Ok(owned
        .then(|| text.trim().to_owned())
        .filter(|name| !name.is_empty()))
}

/// The package of the repositories that holds the firmware file `name`, in any of its
/// compressed forms.
fn provider(ctx: &Context, name: &str) -> ModuleResult<Option<String>> {
    for compression in COMPRESSIONS {
        let path = format!("{FIRMWARE}{name}{compression}");
        let (found, text) = ctx.read_unchecked(cmd!(ctx.shell, "pacman -Fq {path}"))?;
        if let Some(line) = text.lines().next().filter(|_| found) {
            // pacman -Fq prints <repository>/<package>.
            let package = line.rsplit('/').next().unwrap_or(line);
            return Ok(Some(package.to_owned()));
        }
    }
    Ok(None)
}

fn plan(ctx: &Context) -> ModuleResult<Plan> {
    let machine = read_machine(ctx)?;
    let log = kernel_log(ctx)?;
    let mut plan = Plan {
        bluetooth: machine.bluetooth,
        ..Plan::default()
    };
    let mut missing = missing_firmware(&log);
    for path in loaded_firmware(&log) {
        match owner(ctx, &path)? {
            Some(package) => plan.add(&package, format!("firmware {path}")),
            // A file the USB stick loaded that this system lacks.
            None => missing.push(path.trim_start_matches(FIRMWARE).to_owned()),
        }
    }
    if !missing.is_empty() {
        ctx.run(cmd!(ctx.shell, "sudo pacman -Fy --noconfirm"))?;
    }
    for name in missing {
        let bare = COMPRESSIONS
            .iter()
            .filter(|suffix| !suffix.is_empty())
            .find_map(|suffix| name.strip_suffix(suffix))
            .unwrap_or(&name)
            .to_owned();
        match provider(ctx, &bare)? {
            Some(package) => plan.add(&package, format!("missing firmware {bare}")),
            None => plan.unresolved.push(bare),
        }
    }
    for (package, reason) in rules(&machine) {
        plan.add(package, reason);
    }
    Ok(plan)
}

fn show(ctx: &Context, plan: &Plan) {
    for needed in &plan.packages {
        ctx.note(&format!("{}: {}", needed.package, needed.reason));
    }
    for name in &plan.unresolved {
        ctx.note(&format!(
            "a driver asked for the firmware file {name}, which no package holds"
        ));
    }
}

impl Module for Drivers {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base")]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint::default()
    }

    fn named_packages(&self, ctx: &Context) -> Vec<String> {
        plan(ctx).map(|plan| plan.names()).unwrap_or_default()
    }

    fn changes_packages(&self, _ctx: &Context) -> bool {
        true
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        let plan = plan(ctx)?;
        show(ctx, &plan);
        ctx.install_named_packages(&plan.names())?;
        if plan.bluetooth {
            ctx.enable_service(BLUETOOTH_SERVICE, ServiceScope::System)?;
            let _ = ctx.start_service(BLUETOOTH_SERVICE, ServiceScope::System)?;
        }
        Ok(())
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        let plan = plan(ctx)?;
        show(ctx, &plan);
        let manager = ctx.packages();
        let mut absent = Vec::new();
        for name in plan.names() {
            if !manager.installed(ctx, named_spec(&name))? {
                absent.push(name);
            }
        }
        if !absent.is_empty() {
            return Err(format!(
                "this machine needs {}, which {} not installed; run `inayos drivers install`",
                absent.join(", "),
                if absent.len() == 1 { "is" } else { "are" }
            )
            .into());
        }
        if plan.bluetooth && !ctx.service_enabled(BLUETOOTH_SERVICE, ServiceScope::System)? {
            return Err(format!(
                "this machine has Bluetooth, and {BLUETOOTH_SERVICE} is not enabled"
            )
            .into());
        }
        Ok(())
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernel_log_gives_the_loaded_and_the_missing_firmware_files() {
        let log = "\
amdgpu 0000:04:00.0: Loading firmware from /lib/firmware/amdgpu/gc_11_5_2_pfp.bin.zst
amdgpu 0000:04:00.0: f/w decompressing amdgpu/gc_11_5_2_pfp.bin
mt7925e 0000:03:00.0: Loading firmware from /lib/firmware/mediatek/mt7925/WIFI_RAM_CODE_MT7925_1_1.bin.zst
amdgpu 0000:04:00.0: Loading firmware from /lib/firmware/amdgpu/gc_11_5_2_pfp.bin.zst
cfg80211: Loading firmware from /usr/lib/firmware/regulatory.db
iwlwifi 0000:00:14.3: Direct firmware load for iwlwifi-so-a0-gf-a0-89.ucode failed with error -2
iwlwifi 0000:00:14.3: Direct firmware load for iwlwifi-so-a0-gf-a0-89.ucode failed with error -2
";
        assert_eq!(
            loaded_firmware(log),
            [
                "usr/lib/firmware/amdgpu/gc_11_5_2_pfp.bin.zst",
                "usr/lib/firmware/mediatek/mt7925/WIFI_RAM_CODE_MT7925_1_1.bin.zst",
                "usr/lib/firmware/regulatory.db",
            ]
        );
        assert_eq!(missing_firmware(log), ["iwlwifi-so-a0-gf-a0-89.ucode"]);
    }

    /// The hardware of a Lenovo IdeaPad Slim 5 16AGP11 (83S2), read on 2026-12-05.
    #[test]
    fn the_amd_laptop_needs_its_microcode_vulkan_bluetooth_power_modes_and_fwupd() {
        let machine = Machine {
            cpu_vendor: "AuthenticAMD".to_owned(),
            pci_drivers: [
                "amdgpu",
                "amdxdna",
                "ccp",
                "mt7925e",
                "nvme",
                "pcieport",
                "snd_acp_pci",
                "snd_hda_intel",
                "xhci_hcd",
            ]
            .map(str::to_owned)
            .to_vec(),
            bluetooth: true,
            battery: true,
            firmware_updates: true,
        };
        let packages: Vec<&str> = rules(&machine).iter().map(|(name, _)| *name).collect();
        assert_eq!(
            packages,
            [
                "amd-ucode",
                "vulkan-radeon",
                "bluez",
                "power-profiles-daemon",
                "fwupd"
            ]
        );
    }

    #[test]
    fn a_virtual_machine_needs_only_its_microcode() {
        let machine = Machine {
            cpu_vendor: "GenuineIntel".to_owned(),
            pci_drivers: ["qxl", "virtio-pci", "snd_hda_intel"]
                .map(str::to_owned)
                .to_vec(),
            ..Machine::default()
        };
        let packages: Vec<&str> = rules(&machine).iter().map(|(name, _)| *name).collect();
        assert_eq!(packages, ["intel-ucode"]);
    }
}
