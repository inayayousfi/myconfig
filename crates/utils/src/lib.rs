use package_catalog::{AptRepository, Names, Package, Source};

mod files;

pub use files::{ExistingFilePolicy, install_embedded_file, install_embedded_file_with_policy};

/// Package identifier and the tool that will eventually install it.
/// On Arch, official packages use Pacman and AUR packages use Paru.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PackageSpec {
    pub tool: PackageTool,
    pub name: &'static str,
    /// The vendor repository that APT installs the package from, when Ubuntu lacks it.
    pub apt_repository: Option<&'static AptRepository>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackageTool {
    Pacman,
    Paru,
    Apt,
    Winget,
}

/// The package of `names`, the table of one platform, that `package` stands for there.
pub fn resolve_package(package: Package, names: &Names) -> Option<PackageSpec> {
    let (_, source, name) = names.iter().find(|(candidate, ..)| *candidate == package)?;
    let (tool, apt_repository) = match source {
        Source::Pacman => (PackageTool::Pacman, None),
        Source::Aur => (PackageTool::Paru, None),
        Source::Apt => (PackageTool::Apt, None),
        Source::AptVendor(repository) => (PackageTool::Apt, Some(*repository)),
        Source::Winget => (PackageTool::Winget, None),
    };
    Some(PackageSpec {
        tool,
        name,
        apt_repository,
    })
}

#[cfg(test)]
mod tests {
    use package_catalog::{ARCH, UBUNTU, WINDOWS};

    use super::*;

    #[test]
    fn arch_selects_paru_for_aur_packages() {
        assert_eq!(
            resolve_package(Package::Kanata, ARCH),
            Some(PackageSpec {
                tool: PackageTool::Paru,
                name: "kanata-bin",
                apt_repository: None,
            })
        );
        assert_eq!(
            resolve_package(Package::Git, ARCH),
            Some(PackageSpec {
                tool: PackageTool::Pacman,
                name: "git",
                apt_repository: None,
            })
        );
    }

    #[test]
    fn apt_packages_from_a_vendor_carry_its_repository() {
        let spec = resolve_package(Package::Docker, UBUNTU).unwrap();
        assert_eq!(spec.name, "docker-ce");
        assert_eq!(
            spec.apt_repository.map(|repository| repository.id),
            Some("docker")
        );
        let spec = resolve_package(Package::Ripgrep, UBUNTU).unwrap();
        assert_eq!(spec.name, "ripgrep");
        assert_eq!(spec.apt_repository, None);
    }

    #[test]
    fn unavailable_mappings_are_not_invented() {
        assert_eq!(resolve_package(Package::Yazi, WINDOWS), None);
    }
}
