//! `install.sh` against a fake local release, in a temporary home.
//!
//! `install.sh` stays a shell script because `curl | bash` runs it before any binary
//! exists, so these tests run it with bash.
#![cfg(unix)]
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output, Stdio},
};

use repository_tests::{Scratch, repository, run};

/// Publishes a fake archive per platform, whose setup program prints its platform and
/// arguments, and a fake Arch package.
fn release(scratch: &Scratch) -> std::path::PathBuf {
    let release = scratch.0.join("release");
    fs::create_dir_all(&release).unwrap();
    for platform in ["wsl", "ubuntu"] {
        let setup = format!("inayos-{platform}-setup");
        for (name, script) in [
            (&*setup, format!("printf '{platform} %s\\n' \"$*\"")),
            ("inayos-before-claude", String::new()),
        ] {
            let program = scratch.0.join(name);
            fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let archive = format!("inayos-{platform}-x86_64.tar.gz");
        run(Command::new("tar")
            .arg("-czf")
            .arg(release.join(&archive))
            .arg("-C")
            .arg(&scratch.0)
            .args([&*setup, "inayos-before-claude"]));
        publish(&release, &archive);
    }
    let package = "inayos-arch-x86_64.pkg.tar.zst";
    fs::write(release.join(package), "package\n").unwrap();
    publish(&release, package);
    release
}

fn publish(release: &Path, asset: &str) {
    run(Command::new("sh")
        .arg("-c")
        .arg(format!("sha256sum {asset} > {asset}.sha256"))
        .current_dir(release));
}

/// Runs install.sh detached from any terminal, like an unattended run.
fn install(scratch: &Scratch, release: &Path, arguments: &[&str]) -> Output {
    let home = scratch.0.join("home");
    fs::create_dir_all(&home).unwrap();
    Command::new("setsid")
        .arg("bash")
        .arg(repository().join("install.sh"))
        .args(arguments)
        .env("HOME", &home)
        .env(
            "PATH",
            format!(
                "{}:{}",
                scratch.0.join("bin").display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .env(
            "INAYOS_RELEASE_URL",
            format!("file://{}", release.display()),
        )
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn kept(scratch: &Scratch, arguments: &[&str]) -> String {
    let output =
        run(Command::new(scratch.0.join("home/.local/bin/inayos-ubuntu-setup")).args(arguments));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[test]
fn a_named_platform_installs_its_programs_and_passes_the_arguments() {
    let scratch = Scratch::new("install-named");
    let release = release(&scratch);
    let output = install(&scratch, &release, &["ubuntu", "install", "zsh"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "ubuntu install zsh"
    );
    let binary = scratch.0.join("home/.local/bin/inayos-ubuntu-setup");
    assert!(
        scratch
            .0
            .join("home/.local/bin/inayos-before-claude")
            .exists()
    );
    assert!(fs::metadata(&binary).unwrap().permissions().mode() & 0o111 != 0);
    assert_eq!(kept(&scratch, &["verify"]), "ubuntu verify");
}

#[test]
fn an_unattended_run_without_a_command_stops_before_downloading() {
    let scratch = Scratch::new("install-unattended");
    let release = release(&scratch);
    let output = install(&scratch, &release, &["wsl"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("pass a command such as: install"));
    assert!(!scratch.0.join("home/.local/bin").exists());
}

#[test]
fn an_archive_that_does_not_match_its_checksum_is_refused() {
    let scratch = Scratch::new("install-tampered");
    let release = release(&scratch);
    assert!(
        install(&scratch, &release, &["ubuntu-devbox", "list"])
            .status
            .success()
    );
    let asset = release.join("inayos-ubuntu-x86_64.tar.gz");
    let mut tampered = fs::read(&asset).unwrap();
    tampered.extend_from_slice(b"tampered\n");
    fs::write(&asset, tampered).unwrap();
    let output = install(&scratch, &release, &["ubuntu", "list"]);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("does not match its published SHA-256")
    );
    assert_eq!(
        kept(&scratch, &["list"]),
        "ubuntu list",
        "the kept program was replaced"
    );
}

#[test]
fn arch_gets_the_package_through_pacman() {
    let scratch = Scratch::new("install-arch");
    let release = release(&scratch);
    let bin = scratch.0.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let log = scratch.0.join("calls");
    for (name, script) in [
        ("sudo", "exec \"$@\"".to_owned()),
        // It knows no package until it read the package lists.
        (
            "pacman",
            format!(
                r#"case "$1" in
    -Si) [ -e '{log}' ]; exit ;;
    -U) set -- "$1 $2 ${{3##*/}} $(cat "$3")" ;;
esac
printf '%s\n' "$*" >> '{log}'"#,
                log = log.display()
            ),
        ),
        ("inayos-setup", "printf 'arch %s\\n' \"$*\"".to_owned()),
    ] {
        fs::write(bin.join(name), format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    let output = install(&scratch, &release, &["arch-desktop", "install"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "-Syu --noconfirm\n-U --noconfirm inayos-arch-x86_64.pkg.tar.zst package\n"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "arch install"
    );
    assert!(!scratch.0.join("home/.local/bin").exists());
}
