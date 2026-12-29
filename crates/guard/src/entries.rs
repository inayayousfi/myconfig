//! The entries of systemd-boot, in `loader/entries` on the EFI system partition.
//!
//! systemd-boot shows no menu and starts the first entry in its order: by `sort-key`, which
//! puts InayOS before what another system left on the partition, with
//! the entries that have no tries left after all the others. An entry's file name holds its
//! tries, as in `inayos+2-1.conf`: 2 left, 1 used. systemd-boot counts one down before each
//! start, and `systemd-bless-boot` takes the count out of the name once the system is up.
//! So a system that does not start uses up its tries, and the previous system starts next.
use std::path::{Path, PathBuf};

use crate::{boot_files::option_value, snapshots::PreviousSystem};

/// The folder of the entries, from the top of the EFI system partition.
pub const FOLDER: &str = "loader/entries";
/// The names of the two entries, without their tries.
pub const NORMAL: &str = "inayos";
pub const PREVIOUS: &str = "inayos-previous";
/// How many times a changed system may fail to start before the previous one does.
const TRIES: u32 = 2;
/// The tries in an entry's file name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tries {
    pub left: u32,
    pub used: u32,
}

/// An entry's file in the entries folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryFile {
    pub file: String,
    /// None once the entry started a working system.
    pub tries: Option<Tries>,
}

/// The files of the entry `name` among `files`, the names in the entries folder. There is
/// more than one only after a write that was cut short.
pub fn find(files: &[String], name: &str) -> Vec<EntryFile> {
    let entry = |file: &String| {
        let rest = file.strip_suffix(".conf")?.strip_prefix(name)?;
        let tries = match rest.strip_prefix('+') {
            Some(count) => {
                let (left, used) = count.split_once('-').unwrap_or((count, "0"));
                Some(Tries {
                    left: left.parse().ok()?,
                    used: used.parse().ok()?,
                })
            }
            None if rest.is_empty() => None,
            None => return None,
        };
        Some(EntryFile {
            file: file.clone(),
            tries,
        })
    };
    files.iter().filter_map(entry).collect()
}

/// The file name of the normal entry. `current` is its file when the system did not change.
///
/// Without a previous system to start instead, nothing counts: a system that does not start
/// then stops in emergency mode, where it can be repaired, instead of restarting for ever.
/// A failed check leaves it no tries, so the previous system starts. A changed system gets
/// new tries. An unchanged one keeps its count: a system that used up its tries stays out
/// until something changes.
pub fn normal_file(passed: bool, previous: bool, current: Option<&EntryFile>) -> String {
    if !previous {
        return format!("{NORMAL}.conf");
    }
    if !passed {
        return format!("{NORMAL}+0.conf");
    }
    match current {
        Some(EntryFile {
            tries: Some(Tries { left: 0, used: 0 }),
            ..
        })
        | None => format!("{NORMAL}+{TRIES}.conf"),
        Some(entry) => entry.file.clone(),
    }
}

/// What an entry starts. Paths are from the top of the EFI system partition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Starts {
    Kernel {
        kernel: PathBuf,
        /// In the order the kernel reads them: microcode first.
        initrds: Vec<PathBuf>,
        options: String,
    },
    /// A unified kernel image, which holds its own options. `content` identifies what is in
    /// it, because its path stays the same when it changes.
    Image { image: PathBuf, content: String },
}

fn from_top(path: &Path) -> String {
    format!("/{}", path.display())
}

/// The text of the entry `name`. `version` is the snapshot's number, for the entry of the
/// previous system.
pub fn render(name: &str, title: &str, version: Option<u32>, starts: &Starts) -> String {
    let mut text = format!(
        "# Written by inayos-boot-guard after each change to the boot files.\ntitle {}\nsort-key 0-{name}\n",
        title.replace('\n', " ")
    );
    if let Some(number) = version {
        text.push_str(&format!("version {number}\n"));
    }
    match starts {
        Starts::Kernel {
            kernel,
            initrds,
            options,
        } => {
            text.push_str(&format!("linux {}\n", from_top(kernel)));
            for initrd in initrds {
                text.push_str(&format!("initrd {}\n", from_top(initrd)));
            }
            text.push_str(&format!("options {options}\n"));
        }
        Starts::Image { image, content } => {
            text.push_str(&format!("# {content}\nefi {}\n", from_top(image)));
        }
    }
    text
}

/// The snapshot that the entry `text` of the previous system starts.
pub fn snapshot_of(text: &str) -> Option<u32> {
    text.lines()
        .find_map(|line| line.strip_prefix("version ")?.trim().parse().ok())
}

/// The files on the EFI system partition that the entry `text` starts, from the top of the
/// partition.
pub fn files_of(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| {
            let (key, path) = line.split_once(' ')?;
            matches!(key, "linux" | "initrd" | "efi")
                .then(|| PathBuf::from(path.trim_start_matches('/')))
        })
        .collect()
}

/// The options of the normal entry that the previous system replaces or leaves out.
fn replaced(option: &str) -> bool {
    let name = option.split('=').next().unwrap_or(option);
    matches!(
        name,
        "root"
            | "rootflags"
            | "rw"
            | "ro"
            | "initrd"
            | "systemd.volatile"
            | "panic"
            | "systemd.crash_action"
    )
}

/// The kernel options that start `previous`: the snapshot's root as a writable overlay
/// over the read-only snapshot, then the other options of the normal entry `normal`, such
/// as `quiet` and the console colors. None when `normal` has no `root=`.
pub fn previous_cmdline(previous: &PreviousSystem, normal: &str) -> Option<String> {
    let root = option_value(normal, "root")?;
    let mut options = vec![
        format!("root={root}"),
        format!("rootflags=subvol={}", previous.subvolume()),
        "systemd.volatile=overlay".to_owned(),
        "rw".to_owned(),
    ];
    options.extend(
        normal
            .split_whitespace()
            .filter(|option| !replaced(option))
            .map(str::to_owned),
    );
    Some(options.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    /// The names that systemd-boot and systemd-bless-boot give an entry, from the
    /// "Automatic Boot Assessment" document of systemd.
    #[test]
    fn an_entry_is_found_under_each_name_it_takes_through_its_tries() {
        let tries = |file: &str| match find(&files(&["windows.conf", file]), NORMAL).as_slice() {
            [entry] => entry.tries,
            other => panic!("{file}: {other:?}"),
        };
        assert_eq!(tries("inayos.conf"), None);
        assert_eq!(tries("inayos+2.conf"), Some(Tries { left: 2, used: 0 }));
        assert_eq!(tries("inayos+1-1.conf"), Some(Tries { left: 1, used: 1 }));
        assert_eq!(find(&files(&["inayos-previous.conf"]), NORMAL), []);
        assert_eq!(find(&files(&["inayos-previous.conf"]), PREVIOUS).len(), 1);
    }

    #[test]
    fn only_a_changed_system_or_a_repaired_check_gives_new_tries() {
        let current = |file: &str| find(&files(&[file]), NORMAL).pop();
        let after = |passed: bool, file: Option<&str>| {
            normal_file(passed, true, file.and_then(current).as_ref())
        };
        // The first install, and an update that changed the boot files.
        assert_eq!(after(true, None), "inayos+2.conf");
        // A check that passes again after it failed.
        assert_eq!(after(true, Some("inayos+0.conf")), "inayos+2.conf");
        // The same boot files: a system that works stays confirmed, and one that did not
        // start twice stays out.
        assert_eq!(after(true, Some("inayos.conf")), "inayos.conf");
        assert_eq!(after(true, Some("inayos+1-1.conf")), "inayos+1-1.conf");
        assert_eq!(after(true, Some("inayos+0-2.conf")), "inayos+0-2.conf");
        assert_eq!(after(false, Some("inayos.conf")), "inayos+0.conf");
    }

    #[test]
    fn the_previous_system_starts_its_snapshot_and_waits_after_a_crash() {
        let previous = PreviousSystem {
            number: 12,
            description: "pacman -Syu".to_owned(),
            kernel: "vmlinuz-linux".to_owned(),
            initramfs: "initramfs-linux.img".to_owned(),
            microcode: Vec::new(),
        };
        let normal = "root=UUID=1 rootflags=subvol=@ rw quiet panic=15 systemd.crash_action=reboot";
        assert_eq!(
            previous_cmdline(&previous, normal).unwrap(),
            "root=UUID=1 rootflags=subvol=@snapshots/12/snapshot systemd.volatile=overlay rw quiet"
        );
        assert_eq!(previous_cmdline(&previous, "quiet"), None);
    }
}
