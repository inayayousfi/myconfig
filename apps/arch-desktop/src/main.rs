use std::process::ExitCode;

use inayos_interface::Profile;
use inayos_modules::*;

static MODULES: &[&dyn Module] = &[
    &PlasmaVersion,
    &Base {
        packages: Base::ARCH,
        unwanted: &[],
        needs: &[Need::Hard("plasma-version")],
    },
    // Before the modules that install the inayos package from it.
    &InayosRepository,
    // Before drivers, which pick the NVIDIA module of the installed kernel, and before
    // boot-loader, which starts its signed systemd-boot.
    &Kernel::CachyosSigned,
    // Early, so the firmware that Wi-Fi and graphics need is there whatever fails later.
    &Drivers,
    &SystemTuning,
    &WakeSources,
    &Snapshots,
    // Before boot-loader and bootvine, which find the unified kernel image it builds, and before
    // secure-boot, which signs it. The InayOS installer skips it without encryption.
    &Encryption,
    &Hibernation,
    // Before the modules that set KDE defaults, because it installs Plasma and its
    // kreadconfig6 and kwriteconfig6.
    &KdePlasma,
    &Cursor,
    &Battery,
    &Media,
    &Ssh { keys_only: false },
    &Cli,
    &Runtimes {
        bun_installer: false,
    },
    &Flatpak,
    &AppImage,
    &Zsh {
        set_login_shell: true,
    },
    &TerminalTools,
    &Neovim {
        source: NeovimSource::Package,
        clipboard: &[],
    },
    &HerdrCore {
        source: HerdrCoreSource::Package,
    },
    &Herdr,
    &Ghostty,
    &Tailscale,
    &AgentsPackages {
        extra: &[Package::Ydotool],
    },
    &AndroidPhone,
    &Helium,
    &Math,
    // After drivers, whose Vulkan driver Steam needs: pacman would pick any other one.
    &Games,
    &BootLoader,
    &SecureBoot,
    &Bootvine,
    &BootGuard,
    &BootRescue,
    &Maintenance,
    &Kanata {
        start_at_login: false,
    },
    &AxidevOsk,
    &Printing,
    &KanataKde,
    &Handy,
    &Pipewire,
    &Docker { setup_tool: false },
    &AgentConfigStowed { ydotool: true },
    &SshServer,
    &GitConfig { windows_ssh: false },
    &Login,
    &EnvironmentInventory::ARCH_DESKTOP,
];

const PACKAGE_SYSTEM: PackageSystem = PackageSystem::Arch;

fn running_in_wsl() -> bool {
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .unwrap_or_default()
        .to_ascii_lowercase();
    std::env::var_os("WSL_DISTRO_NAME").is_some()
        || kernel.contains("microsoft")
        || kernel.contains("wsl")
}

/// The value of `name` in the text of `/etc/os-release`.
fn os_release_field<'a>(release: &'a str, name: &str) -> Option<&'a str> {
    release
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(field, _)| *field == name)
        .map(|(_, value)| value.trim_matches('"'))
}

/// Whether the system is built on Arch, such as CachyOS, so pacman updates it.
fn derives_from_arch(release: &str) -> bool {
    os_release_field(release, "ID_LIKE")
        .is_some_and(|like| like.split_whitespace().any(|id| id == "arch"))
}

fn main() -> ExitCode {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let id = os_release_field(&release, "ID").unwrap_or("unknown");
    let refusal = (id != "arch" || running_in_wsl()).then(|| {
        format!("the InayOS desktop installer requires Arch Linux outside WSL; detected {id}")
    });
    if let Some(refusal) = &refusal
        && (running_in_wsl() || !derives_from_arch(&release))
    {
        eprintln!("error: {refusal}");
        return ExitCode::FAILURE;
    }
    inayos_interface::main(Profile {
        title: "InayOS desktop",
        package_system: PACKAGE_SYSTEM,
        modules: MODULES,
        update_only: refusal,
    })
}

#[cfg(test)]
mod tests {
    use inayos_modules::{EnvironmentInventory, Need, runner::need_problems, unnamed_packages};

    use super::{MODULES, PACKAGE_SYSTEM, derives_from_arch};

    #[test]
    fn only_systems_built_on_arch_count_as_its_derivatives() {
        assert!(derives_from_arch("ID=cachyos\nID_LIKE=arch\n"));
        assert!(derives_from_arch("ID_LIKE=\"other arch\"\n"));
        assert!(!derives_from_arch("ID=ubuntu\nID_LIKE=debian\n"));
        assert!(!derives_from_arch("ID=fedora\n"));
    }

    #[test]
    fn every_need_comes_earlier_and_every_hard_need_is_in_the_profile() {
        assert_eq!(need_problems(MODULES), Vec::<String>::new());
    }

    #[test]
    fn the_environment_inventory_describes_the_modules_of_the_profile() {
        assert_eq!(
            EnvironmentInventory::ARCH_DESKTOP.claim_problems(MODULES),
            Vec::<String>::new()
        );
    }

    #[test]
    fn every_package_has_a_name_on_the_package_system() {
        assert_eq!(unnamed_packages(MODULES, PACKAGE_SYSTEM), []);
    }

    /// Whether `name` needs the Plasma version check, directly or through other needs.
    fn waits_for_plasma(name: &str) -> bool {
        if name == "plasma-version" {
            return true;
        }
        let module = MODULES
            .iter()
            .find(|module| module.name() == name)
            .unwrap_or_else(|| panic!("the profile lacks {name}"));
        module.needs().iter().any(|need| match need {
            Need::Hard(needed) => waits_for_plasma(needed),
            // The check comes first, so it is one of the earlier modules.
            Need::EveryEarlier => true,
            Need::Soft(_) => false,
        })
    }

    #[test]
    fn no_module_runs_when_the_plasma_version_check_fails() {
        for module in MODULES {
            assert!(
                waits_for_plasma(module.name()),
                "{} runs even when the Plasma version is unsupported",
                module.name()
            );
        }
    }

    #[test]
    fn the_profile_is_the_full_desktop() {
        let names: Vec<_> = MODULES.iter().map(|module| module.name()).collect();
        for wanted in [
            "inayos-repository",
            "system-tuning",
            "wake-sources",
            "battery",
            "axidev-osk",
            "ghostty",
            "kde-plasma",
            "cursor",
            "printing",
            "boot-loader",
            "kernel",
            "kanata",
            "kanata-kde",
            "handy",
            "pipewire",
            "docker",
            "media",
            "flatpak",
            "appimage",
            "helium",
            "math",
            "games",
            "bootvine",
            "snapshots",
            "encryption",
            "hibernation",
            "secure-boot",
            "boot-guard",
            "maintenance",
            "herdr-core",
            "herdr",
            "agent-config",
            "git-config",
            "login",
        ] {
            assert!(names.contains(&wanted), "the InayOS desktop lacks {wanted}");
        }
        assert_eq!(
            names[0], "plasma-version",
            "Plasma is checked before anything changes"
        );
    }
}
