//! The updates against fake programs in a temporary home.
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use inayos_system::{Plain, System};
use xshell::Shell;

use super::*;

struct Machine {
    root: PathBuf,
    home: PathBuf,
    shell: Shell,
}

impl Machine {
    /// A home whose PATH holds only fake programs and the shell's own folder.
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("inayos-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        fs::create_dir_all(home.join(".local/bin")).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        for program in ["sh", "cat", "cmp", "cp", "mkdir", "mv", "env", "rm"] {
            let real = ["/usr/bin", "/bin"]
                .iter()
                .map(|folder| Path::new(folder).join(program))
                .find(|path| path.exists())
                .unwrap();
            std::os::unix::fs::symlink(real, root.join("bin").join(program)).unwrap();
        }
        let shell = Shell::new().unwrap();
        shell.set_var("PATH", root.join("bin"));
        shell.set_var("HOME", &home);
        shell.set_var("INAYOS_TEST_ROOT", &root);
        shell.set_var("INAYOS_TEST_LOG", root.join("calls"));
        Self { root, home, shell }
    }

    fn system(&self) -> System<'_> {
        System::new(&self.shell, &self.home, &Plain)
    }

    /// A program that writes its call down, then runs `script`. A child process writes the
    /// file, so no other test's child inherits it open for writing.
    fn program(&self, path: &Path, script: &str) {
        let name = path.file_name().unwrap().to_str().unwrap();
        let text =
            format!("#!/bin/sh\nprintf '{name} %s\\n' \"$*\" >> \"$INAYOS_TEST_LOG\"\n{script}");
        let status = Command::new("/bin/sh")
            .args(["-c", r#"printf '%s\n' "$1" > "$2" && chmod 755 "$2""#, "sh"])
            .arg(text)
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn fake(&self, name: &str, script: &str) {
        self.program(&self.root.join("bin").join(name), script);
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.root.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Runs the updates of `updates` that this machine has.
    fn update(&self, updates: &[&Update]) -> Report {
        let system = self.system();
        let (found, failures) = present(&system, updates);
        assert_eq!(failures, Vec::<String>::new());
        run_each(&system, &found)
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn missing_tools_are_skipped_and_a_failure_stops_no_other_update() {
    let machine = Machine::new("agents");
    machine.fake("paru", "");
    let agent = |name: &str, exit: u8| {
        machine.program(
            &machine.home.join(".local/bin").join(name),
            &format!("exit {exit}"),
        );
    };
    agent("claude", 1);
    agent("agy", 0);
    let updates = [&PACMAN, &FLATPAK, &CLAUDE_CODE, &PI, &ANTIGRAVITY, &PROTON];
    // Pi, Flatpak and Proton are not installed, which is no failure; Claude's is named.
    let report = machine.update(&updates);
    assert!(report.failed);
    assert_eq!(report.lines.len(), 3, "{:?}", report.lines);
    assert!(report.lines[1].starts_with("✗ Claude Code: "));
    assert_eq!(
        machine.calls(),
        [
            "paru -Syu --noconfirm",
            "claude update",
            "agy update",
            "agy server restart --wait",
        ]
    );

    agent("claude", 0);
    agent("pi", 0);
    assert!(!machine.update(&[&CLAUDE_CODE, &PI]).failed);
    assert!(
        machine
            .calls()
            .contains(&"pi update --all --no-approve".to_owned())
    );
}

#[test]
fn antigravity_restarts_its_remote_control_service_when_installed() {
    let machine = Machine::new("antigravity");
    machine.program(&machine.home.join(".local/bin/agy"), "exit 0");
    machine.fake("systemctl", "exit 0");
    let unit = machine
        .home
        .join(".config/systemd/user/antigravity-cli-daemon.service");
    fs::create_dir_all(unit.parent().unwrap()).unwrap();
    fs::write(&unit, "").unwrap();

    let report = machine.update(&[&ANTIGRAVITY]);
    assert!(!report.failed, "{:?}", report.lines);
    assert_eq!(
        machine.calls(),
        [
            "agy update",
            "agy server restart --wait",
            "systemctl --user try-restart antigravity-cli-daemon.service",
        ]
    );
}

#[test]
fn a_name_selects_one_update_and_an_unknown_name_lists_them() {
    let updates = [PACMAN, FLATPAK, PROTON];
    let names = |wanted: &[&str]| {
        let wanted: Vec<String> = wanted.iter().map(|name| (*name).to_owned()).collect();
        select(&updates, &wanted)
            .map(|found| found.iter().map(|update| update.name).collect::<Vec<_>>())
    };
    assert_eq!(names(&[]).unwrap(), ["system", "flatpak", "proton"]);
    assert_eq!(names(&["proton", "system"]).unwrap(), ["system", "proton"]);
    assert_eq!(
        names(&["steam"]).unwrap_err().to_string(),
        "unknown update steam; choose from: system, flatpak, proton"
    );
}

#[test]
fn proton_updates_while_steams_marker_files_exist_and_keeps_those_of_steam() {
    let machine = Machine::new("proton");
    machine.fake(
        "protonplus",
        r#"[ -e "$HOME/.local/share/Steam/steamclient.dll" ] || exit 1
[ -e "$HOME/.local/share/Steam/steamclient64.dll" ] || exit 1"#,
    );
    let steam = machine.home.join(".local/share/Steam");
    fs::create_dir_all(steam.join("compatibilitytools.d/Proton-GE Latest")).unwrap();
    fs::write(steam.join("steamclient.dll"), "steam").unwrap();
    let report = machine.update(&[&PROTON]);
    assert!(!report.failed, "{:?}", report.lines);
    assert_eq!(machine.calls(), ["protonplus update steam-system"]);
    assert_eq!(
        fs::read_to_string(steam.join("steamclient.dll")).unwrap(),
        "steam"
    );
    assert!(!steam.join("steamclient64.dll").exists());
}

/// The signed kernel updates only when InayOS set up CachyOS's repository, takes the NVIDIA
/// packages only when they are installed, and replaces the loader only when it changed.
#[test]
fn the_signed_kernel_updates_from_its_repository_and_replaces_a_changed_loader() {
    let machine = Machine::new("kernel");
    let esp = machine.root.join("esp");
    let loader = esp.join("EFI/cachyos-eac/systemd-bootx64.efi");
    fs::create_dir_all(loader.parent().unwrap()).unwrap();
    fs::write(&loader, "MZ old").unwrap();
    machine.fake(
        "test",
        r#"[ "$*" = "-f /etc/pacman.d/inayos-cachyos.conf" ] && [ -e "$INAYOS_TEST_ROOT/repository" ]"#,
    );
    machine.fake(
        "pacman",
        r#"case "$1 $2" in
    "-Q linux-cachyos-eac" | "-Qq linux-cachyos-eac" | "-Qq cachyos-eac-signing-key") exit 0 ;;
    "-Q "* | "-Qq "*) exit 1 ;;
    -Sddp*) echo loader.pkg.tar.zst ;;
esac"#,
    );
    machine.fake("pacman-key", "");
    machine.fake("bsdtar", "printf 'MZ new'");
    machine.fake("findmnt", "echo vfat");
    machine.fake("sync", "");
    // Runs the command on the test's own EFI system partition.
    machine.fake(
        "sudo",
        r#"program=$1; shift; count=$#
while [ "$count" -gt 0 ]; do
    case "$1" in /efi/*) set -- "$@" "$INAYOS_TEST_ROOT/esp/${1#/efi/}" ;; *) set -- "$@" "$1" ;; esac
    shift; count=$((count - 1))
done
case "$program" in
    test) [ "$@" ] ;;
    install) shift 2; cp "$1" "$2" ;;
    *) "$program" "$@" ;;
esac"#,
    );
    assert_eq!(
        machine.update(&[&SIGNED_KERNEL]).lines,
        ["There was nothing to update."]
    );

    fs::write(machine.root.join("repository"), "").unwrap();
    let report = machine.update(&[&SIGNED_KERNEL]);
    assert!(!report.failed, "{:?}", report.lines);
    assert!(machine.calls().contains(
        &"pacman -S --needed --noconfirm cachyos/linux-cachyos-eac cachyos/cachyos-eac-signing-key"
            .to_owned()
    ));
    assert_eq!(fs::read_to_string(&loader).unwrap(), "MZ new");

    let moves = |machine: &Machine| {
        let calls = machine.calls();
        calls
            .iter()
            .filter(|call| call.starts_with("sudo mv"))
            .count()
    };
    assert_eq!(moves(&machine), 1);
    machine.update(&[&SIGNED_KERNEL]);
    assert_eq!(moves(&machine), 1, "an unchanged loader stays");
}

#[test]
fn adwaita_cursor_updates_only_when_a_newer_gnome_shell_release_exists() {
    let machine = Machine::new("cursor");
    machine.fake(
        "curl",
        r#"case "$*" in
    *gitlab.gnome.org/api/v4/projects/GNOME%2Fgnome-shell/repository/tags*)
        printf '[{"name":"51.2"},{"name":"51.rc"}]\n' ;;
    *gitlab.gnome.org/GNOME/gnome-shell/-/archive/*)
        while [ "$#" -gt 1 ]; do [ "$1" = -o ] && output="$2"; shift; done
        printf 'fake-tarball' > "$output" ;;
    *) exit 1 ;;
esac"#,
    );
    machine.fake(
        "tar",
        r#"while [ "$#" -gt 1 ]; do [ "$1" = -C ] && dest="$2"; shift; done
mkdir -p "$dest/gnome-shell-51.2/data/cursor-theme/icons/Adwaita/cursors_scalable/default"
printf '<svg/>' > "$dest/gnome-shell-51.2/data/cursor-theme/icons/Adwaita/cursors_scalable/default/default.svg"
printf '[{"filename":"default.svg","hotspot_x":8,"hotspot_y":7,"nominal_size":24}]\n' > "$dest/gnome-shell-51.2/data/cursor-theme/icons/Adwaita/cursors_scalable/default/metadata.json""#,
    );
    machine.fake(
        "kcursorgen",
        r#"while [ "$#" -gt 1 ]; do [ "$1" = --xcursor-dir ] && out="$2"; shift; done
mkdir -p "$out"
printf 'xcursor' > "$out/default""#,
    );
    machine.fake("xcursorgen", "exit 0");

    // Skipped until the cursor theme exists.
    assert_eq!(
        machine.update(&[&ADWAITA_CURSOR]).lines,
        ["There was nothing to update."]
    );

    let theme = machine.home.join(".local/share/icons/Adwaita-Scalable");
    fs::create_dir_all(&theme).unwrap();
    fs::write(theme.join("version"), "51.1\n").unwrap();

    let report = machine.update(&[&ADWAITA_CURSOR]);
    assert!(!report.failed, "{:?}", report.lines);
    assert_eq!(
        fs::read_to_string(theme.join("version")).unwrap().trim(),
        "51.2"
    );
    assert!(theme.join("cursors_scalable/default/default.svg").is_file());
    assert!(theme.join("cursors/default").is_file());

    let kcursorgen_runs = |machine: &Machine| {
        machine
            .calls()
            .iter()
            .filter(|call| call.starts_with("kcursorgen "))
            .count()
    };
    assert_eq!(kcursorgen_runs(&machine), 1);

    // Already at 51.2 and complete, so a second run skips rebuilding.
    let second = machine.update(&[&ADWAITA_CURSOR]);
    assert!(!second.failed, "{:?}", second.lines);
    assert_eq!(kcursorgen_runs(&machine), 1);
}
