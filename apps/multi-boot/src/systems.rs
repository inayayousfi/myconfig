//! The systems that this computer can restart into, read from what the firmware and
//! systemd-boot say without any right.
use std::{fmt, str::FromStr};

/// The systemd-boot entry of the previous system, which the boot guard writes.
pub const PREVIOUS_ENTRY: &str = "inayos-previous.conf";
/// The label of InayOS's own firmware boot entry.
const OWN_LABEL: &str = "InayOS";

/// What the next start is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The firmware boot entry of this number, such as `0003`.
    Firmware(String),
    /// InayOS as it was before the last update.
    Previous,
}

impl fmt::Display for Target {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Target::Firmware(number) => formatter.write_str(number),
            Target::Previous => formatter.write_str("previous"),
        }
    }
}

impl FromStr for Target {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if text == "previous" {
            return Ok(Target::Previous);
        }
        if text.len() == 4 && text.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(Target::Firmware(text.to_owned()));
        }
        Err("it is neither `previous` nor the number of a firmware boot entry".to_owned())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct System {
    pub target: Target,
    pub name: String,
}

/// The other systems of `listing`, the output of `efibootmgr`, whose lines read
/// `Boot0003* <label>\t<device path>`, without the star for an inactive entry. An entry counts
/// when it starts a file on a partition that `present` finds by its GUID: the firmware also
/// lists networks, empty drives and disks that are gone.
pub fn firmware(listing: &str, present: impl Fn(&str) -> bool) -> Vec<System> {
    let current = listing
        .lines()
        .find_map(|line| line.strip_prefix("BootCurrent: "))
        .map(str::trim);
    let mut paths = Vec::new();
    let mut systems = Vec::new();
    for line in listing.lines() {
        let Some((number, rest)) = line
            .strip_prefix("Boot")
            .and_then(|line| line.split_at_checked(4))
        else {
            continue;
        };
        let Some((label, path)) = rest
            .strip_prefix("* ")
            .and_then(|text| text.split_once('\t'))
        else {
            continue;
        };
        let label = label.trim();
        if !number.chars().all(|c| c.is_ascii_hexdigit())
            || Some(number) == current
            || label == OWN_LABEL
            || !path.to_ascii_lowercase().contains(".efi")
            || !partition(path).is_some_and(&present)
            || paths.contains(&path)
        {
            continue;
        }
        paths.push(path);
        systems.push(System {
            target: Target::Firmware(number.to_owned()),
            name: match label {
                "Windows Boot Manager" => "Windows".to_owned(),
                label => label.to_owned(),
            },
        });
    }
    systems
}

/// The partition GUID in a device path such as `HD(1,GPT,<guid>,0x800,0x32000)/<file>`.
fn partition(path: &str) -> Option<&str> {
    path.split_once("HD(")?.1.split(',').nth(2)
}

/// Whether `entries`, the bytes of the variable `LoaderEntries`, names the previous system:
/// 4 attribute bytes, then the entries in UTF-16, each one ended by a zero.
pub fn has_previous(entries: &[u8]) -> bool {
    let units: Vec<u16> = entries
        .get(4..)
        .unwrap_or_default()
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    units
        .split(|unit| *unit == 0)
        .any(|name| String::from_utf16_lossy(name) == PREVIOUS_ENTRY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_other_systems_on_a_disk_that_is_there_show() {
        let listing = "BootCurrent: 0003\nTimeout: 0 seconds\nBootOrder: 0003,0001\n\
            Boot0000* UiApp\tFvVol(7cb8bdc9)/FvFile(462caa21)\n\
            Boot0001* Windows Boot Manager\tHD(1,GPT,aaaa,0x800,0x32000)/\\EFI\\Microsoft\\Boot\\bootmgfw.efi57494e\n\
            Boot0002* UEFI PXEv4 (MAC:525400123456)\tPciRoot(0x0)/MAC(525400123456,0)\n\
            Boot0003* InayOS\tHD(1,GPT,bbbb,0x800,0x32000)/\\EFI\\systemd\\systemd-bootx64.efi\n\
            Boot0004* FreeBSD\tHD(1,GPT,aaaa,0x800,0x32000)/\\EFI\\freebsd\\loader.efi\n\
            Boot0005* ubuntu\tHD(1,GPT,gone,0x800,0x32000)/\\EFI\\ubuntu\\shimx64.efi\n\
            Boot0006  Fedora\tHD(1,GPT,aaaa,0x800,0x32000)/\\EFI\\fedora\\shimx64.efi\n\
            Boot2001* EFI USB Device\tRC\n";
        let systems = firmware(listing, |guid| guid != "gone");
        let shown: Vec<_> = systems
            .iter()
            .map(|system| (system.target.to_string(), system.name.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("0001".to_owned(), "Windows"),
                ("0004".to_owned(), "FreeBSD")
            ]
        );
    }

    #[test]
    fn the_previous_system_shows_when_systemd_boot_lists_its_entry() {
        let variable = |names: &[&str]| {
            let mut bytes = vec![6, 0, 0, 0];
            for name in names {
                for unit in name.encode_utf16().chain([0]) {
                    bytes.extend(unit.to_le_bytes());
                }
            }
            bytes
        };
        assert!(has_previous(&variable(&["inayos.conf", PREVIOUS_ENTRY])));
        assert!(!has_previous(&variable(&["inayos.conf"])));
        assert!(!has_previous(&[]));
    }

    #[test]
    fn a_target_is_only_the_previous_system_or_an_entry_number() {
        assert_eq!("previous".parse(), Ok(Target::Previous));
        assert_eq!("000A".parse(), Ok(Target::Firmware("000A".to_owned())));
        for text in ["", "3", "--delete", "00031", "zzzz"] {
            assert!(text.parse::<Target>().is_err(), "{text}");
        }
    }
}
