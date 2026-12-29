//! The program and the Zsh shortcuts that run it, with a fake `claude` in a temporary home.
#![cfg(unix)]
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output},
};

use serde_json::{Value, json};

struct Home {
    root: PathBuf,
    home: PathBuf,
    project: PathBuf,
}

impl Home {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("inayos-claude-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        // macOS and some systems reach the temporary folder through a link.
        let root = root.canonicalize().unwrap();
        let home = root.join("home");
        let project = root.join("project with spaces");
        // The plugin runs go, whose telemetry child would write into the home during cleanup.
        // Go ignores a GOTELEMETRY variable and reads only this mode file.
        fs::create_dir_all(home.join(".config/go/telemetry")).unwrap();
        fs::write(home.join(".config/go/telemetry/mode"), "off").unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(&project).unwrap();
        symlink(
            env!("CARGO_BIN_EXE_inayos-before-claude"),
            root.join("bin/inayos-before-claude"),
        )
        .unwrap();
        // Each argument on its own line, so arguments with spaces stay intact.
        let claude = root.join("bin/claude");
        fs::write(
            &claude,
            "#!/bin/sh\nprintf '%s\\n' \"$@\" >> \"$HOME/claude-calls\"\n",
        )
        .unwrap();
        fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
        let home = Self {
            root,
            home,
            project,
        };
        fs::write(home.state(), home.original().to_string()).unwrap();
        home
    }

    fn state(&self) -> PathBuf {
        self.home.join(".claude.json")
    }

    fn lock(&self) -> PathBuf {
        self.home.join(".claude.json.lock")
    }

    fn key(&self) -> &str {
        self.project.to_str().unwrap()
    }

    fn original(&self) -> Value {
        json!({
            "oauthAccount": {"test": "preserve"},
            "cost": 0.1234567890123456,
            "projects": {self.key(): {"allowedTools": ["Read", "Bash(git status)"]}},
        })
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            // Only system programs and the fakes, never the user's installed tools.
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.root.join("bin").display()),
            )
            .env_remove("CLAUDE_CONFIG_DIR")
            .current_dir(&self.project);
        command
    }

    /// Runs a command line with the Zsh plugin loaded.
    fn shell(&self, line: &str) -> Command {
        let plugin = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../dotfiles/zsh/.oh-my-zsh/custom/plugins/inaya/inaya.plugin.zsh");
        let mut command = self.command("zsh");
        command
            .args(["-f", "-c", r#"source "$1"; eval "$2""#, "test"])
            .arg(plugin)
            .arg(line);
        command
    }

    fn git(&self, arguments: &[&str]) {
        let output = self
            .command("git")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
            ])
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(arguments)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.home.join("claude-calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn succeeded(output: &Output) {
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn the_shortcuts_trust_the_project_and_forward_their_arguments() {
    for (shortcut, first) in [
        ("cco", &["--dangerously-skip-permissions"][..]),
        (
            "ccor",
            &["remote-control", "--permission-mode", "bypassPermissions"],
        ),
    ] {
        let home = Home::new(shortcut);
        succeeded(
            &home
                .shell(&format!(r#"{shortcut} --continue "prompt with spaces""#))
                .output()
                .unwrap(),
        );
        let mut expected = home.original();
        expected["hasCompletedOnboarding"] = json!(true);
        expected["projects"][home.key()]["hasTrustDialogAccepted"] = json!(true);
        assert_eq!(read(&home.state()), expected);
        assert_eq!(
            home.calls(),
            [first, &["--continue", "prompt with spaces"]].concat()
        );
        assert!(!home.lock().exists());
        assert_eq!(
            read(&home.home.join(".claude.json.before-inayos")),
            home.original(),
            "the backup holds the earlier state"
        );
        let mode = fs::metadata(home.state()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        // A second run has nothing to change, so the backup keeps the state from before.
        succeeded(&home.shell(shortcut).output().unwrap());
        assert_eq!(
            read(&home.home.join(".claude.json.before-inayos")),
            home.original()
        );
    }
}

#[test]
fn a_linked_worktree_trusts_the_main_checkout() {
    let home = Home::new("worktree");
    home.git(&["init", "--quiet"]);
    home.git(&["commit", "--quiet", "--allow-empty", "-m", "Fixture"]);
    let worktree = home.root.join("linked worktree");
    let path = worktree.to_str().unwrap();
    home.git(&["worktree", "add", "--quiet", "-b", "fixture", path]);
    let nested = worktree.join("nested");
    fs::create_dir(&nested).unwrap();
    succeeded(&home.shell("ccor").current_dir(&nested).output().unwrap());
    let projects = &read(&home.state())["projects"];
    assert_eq!(projects[home.key()]["hasTrustDialogAccepted"], true);
    assert_eq!(projects.as_object().unwrap().len(), 1);
}

#[test]
fn the_home_folder_is_never_trusted() {
    let home = Home::new("home");
    let before = fs::read(home.state()).unwrap();
    let output = home.shell("ccor").current_dir(&home.home).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Enter a project directory first"));
    assert_eq!(fs::read(home.state()).unwrap(), before);
    assert!(home.calls().is_empty());

    succeeded(&home.shell("cco").current_dir(&home.home).output().unwrap());
    let mut expected = home.original();
    expected["hasCompletedOnboarding"] = json!(true);
    assert_eq!(read(&home.state()), expected);
}

#[test]
fn a_damaged_state_stops_the_launch_and_stays_as_it_is() {
    let home = Home::new("damaged");
    fs::write(home.state(), "{broken").unwrap();
    assert!(!home.shell("cco").output().unwrap().status.success());
    assert_eq!(fs::read_to_string(home.state()).unwrap(), "{broken");
    assert!(home.calls().is_empty());
    assert!(!home.lock().exists());
}

/// JavaScript writes half of an emoji when it cuts a text inside one.
#[test]
fn a_text_cut_inside_an_emoji_stays_as_it_is() {
    let home = Home::new("half-pair");
    let texts =
        r#""cut": "a \ud83d", "backslash": "\\ud83d", "whole": "\ud83d\ude00", "low": "\ude00b""#;
    fs::write(home.state(), format!("{{{texts}}}")).unwrap();
    succeeded(&home.shell("cco").output().unwrap());
    let state = fs::read_to_string(home.state()).unwrap();
    for kept in [
        r#""cut": "a \ud83d""#,
        r#""backslash": "\\ud83d""#,
        r#""whole": "😀""#,
        r#""low": "\ude00b""#,
        r#""hasCompletedOnboarding": true"#,
    ] {
        assert!(state.contains(kept), "{kept} is not in {state}");
    }
}

#[test]
fn another_configuration_folder_has_its_own_state() {
    let home = Home::new("configured");
    let folder = home.root.join("custom config");
    fs::create_dir(&folder).unwrap();
    let state = folder.join(".claude.json");
    fs::write(&state, home.original().to_string()).unwrap();
    let before = fs::read(home.state()).unwrap();
    succeeded(
        &home
            .shell("ccor")
            .env("CLAUDE_CONFIG_DIR", &folder)
            .output()
            .unwrap(),
    );
    assert_eq!(
        read(&state)["projects"][home.key()]["hasTrustDialogAccepted"],
        true
    );
    assert_eq!(fs::read(home.state()).unwrap(), before);
}

#[test]
fn a_state_that_claude_holds_stops_the_launch() {
    let home = Home::new("busy");
    fs::create_dir(home.lock()).unwrap();
    let before = fs::read(home.state()).unwrap();
    let output = home.shell("ccor").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("state is busy"));
    assert_eq!(fs::read(home.state()).unwrap(), before);
    assert!(home.lock().is_dir());
    assert!(home.calls().is_empty());
}
