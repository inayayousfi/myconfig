//! Fake system programs in a temporary home, for the tests of every crate with modules.
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
};

use xshell::Shell;

use crate::{
    Arch, Context, Event, Interaction, Platform, RunMode, Setting, Ubuntu, Unanswered,
    runner::{InstallError, InstallReport},
    state::StateStore,
};

/// Answers every question the same way, or not at all when `reply` is `None`.
pub struct Answers {
    reply: Option<bool>,
    pub questions: RefCell<Vec<String>>,
    pub notes: RefCell<Vec<String>>,
    pub events: RefCell<Vec<Event>>,
}

impl Answers {
    pub fn new(reply: Option<bool>) -> Self {
        Self {
            reply,
            questions: RefCell::new(Vec::new()),
            notes: RefCell::new(Vec::new()),
            events: RefCell::new(Vec::new()),
        }
    }
}

impl Interaction for Answers {
    fn output(&self, _line: &str) {}
    fn note(&self, message: &str) {
        self.notes.borrow_mut().push(message.to_owned());
    }
    fn confirm(&self, question: &str) -> Result<bool, Unanswered> {
        self.questions.borrow_mut().push(question.to_owned());
        self.reply.ok_or_else(|| Unanswered {
            question: question.to_owned(),
        })
    }
    fn has_terminal(&self) -> bool {
        false
    }
    fn with_terminal(&self, command: &mut Command) -> std::io::Result<ExitStatus> {
        command.status()
    }
    fn event(&self, event: Event) {
        self.events.borrow_mut().push(event);
    }
}

/// Fake `sudo`: it resets the environment as the real one does, keeping the variables named
/// by `--preserve-env=` and those the sandbox itself needs, then runs its command.
pub const SUDO: &str = r#"keep="PATH HOME USER INAYOS_TEST_ROOT INAYOS_TEST_LOG"
while :; do
    case "$1" in
        --preserve-env=*) keep="$keep $(printf '%s' "${1#*=}" | tr , ' ')"; shift ;;
        -*) shift ;;
        *) break ;;
    esac
done
count=$#
for name in $keep; do
    eval "isset=\${$name+x}"
    [ -n "$isset" ] && eval "set -- \"\$@\" \"$name=\$$name\""
done
while [ "$count" -gt 0 ]; do set -- "$@" "$1"; shift; count=$((count - 1)); done
exec env -i "$@""#;

/// A temporary home with fake programs first on PATH, for one package system. Fake
/// `sudo` resets the environment and runs its command directly. The fake package programs, `pacman` and `paru` on
/// Arch or `apt-get` and `dpkg-query` on APT, keep installed packages as files under
/// `installed/`.
pub struct Sandbox {
    pub root: PathBuf,
    pub home: PathBuf,
    pub shell: Shell,
    platform: &'static dyn Platform,
}

impl Sandbox {
    pub fn new(name: &str) -> Self {
        Self::for_system(name, &Arch)
    }

    pub fn for_system(name: &str, platform: &'static dyn Platform) -> Self {
        let root =
            std::env::temp_dir().join(format!("inayos-behavior-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        for directory in [&home, &root.join("bin"), &root.join("installed")] {
            fs::create_dir_all(directory).unwrap();
        }
        let shell = Shell::new().unwrap();
        shell.set_var(
            "PATH",
            format!("{}:/usr/bin:/bin", root.join("bin").display()),
        );
        shell.set_var("HOME", &home);
        shell.set_var("XDG_CONFIG_HOME", home.join(".config"));
        shell.set_var("USER", "tester");
        shell.set_var("INAYOS_TEST_ROOT", &root);
        shell.set_var("INAYOS_TEST_LOG", root.join("calls"));
        let sandbox = Self {
            root,
            home,
            shell,
            platform,
        };
        sandbox.fake("sudo", SUDO);
        // Never reach the real paru or the AUR: paru counts as installed, and installs
        // the same way as the fake pacman.
        fs::write(sandbox.root.join("installed/paru"), "").unwrap();
        sandbox.fake(
            "paru",
            r#"printf 'paru %s\n' "$*" >> "$INAYOS_TEST_LOG"
for name in "$@"; do case "$name" in -*) ;; *) : > "$INAYOS_TEST_ROOT/installed/$name" ;; esac; done"#,
        );
        sandbox.fake(
            "pacman",
            r#"printf 'pacman %s\n' "$*" >> "$INAYOS_TEST_LOG"
installed="$INAYOS_TEST_ROOT/installed"
case "$1" in
    -Q) [ "$2" = plasma-workspace ] && { printf 'plasma-workspace 6.7.4-1\n'; exit 0; }
        [ -e "$installed/$2" ] ;;
    -Qq) [ -e "$installed/$2" ] ;;
    -U) shift; for file in "$@"; do case "$file" in -*) ;; *) printf 'local %s\n' "$file" >> "$INAYOS_TEST_LOG" ;; esac; done ;;
    -Qi) printf 'Name            : %s\nRequired By     : %s\n' "$2" "$(cat "$INAYOS_TEST_ROOT/required-by/$2" 2>/dev/null || echo None)" ;;
    -Qqo) exit 1 ;;
    -Syu) ;;
    -S) shift; for name in "$@"; do case "$name" in -*) ;; *) : > "$installed/${name##*/}" ;; esac; done ;;
    -R|-Rs) shift; for name in "$@"; do case "$name" in -*) ;; *) rm -f "$installed/$name" ;; esac; done ;;
    -Rsc) shift; for name in "$@"; do case "$name" in -*) ;; *) for dependent in $(cat "$INAYOS_TEST_ROOT/required-by/$name" 2>/dev/null); do rm -f "$installed/$dependent"; done; rm -f "$installed/$name" ;; esac; done ;;
esac"#,
        );
        if platform.name() == Ubuntu.name() {
            // `depends/<package>` lists the dependencies that installing it adds, which
            // `auto/` marks as installed automatically.
            sandbox.fake(
                "apt-get",
                r#"printf 'apt-get %s\n' "$*" >> "$INAYOS_TEST_LOG"
root="$INAYOS_TEST_ROOT"
case " $* " in *" --simulate autoremove "*) simulate=1 ;; esac
action="$1"; shift
if [ -n "$simulate" ]; then
    for auto in "$root"/auto/*; do
        name="${auto##*/}"
        [ -e "$root/installed/$name" ] || continue
        needed=
        for list in "$root"/depends/*; do
            [ -e "$root/installed/${list##*/}" ] && grep -Fxq "$name" "$list" && needed=1
        done
        [ -n "$needed" ] || printf 'Remv %s [1.0]\n' "$name"
    done
    exit 0
fi
for name in "$@"; do
    case "$action:$name" in
        *:-*) ;;
        install:*) : > "$root/installed/$name"
            [ -e "$root/depends/$name" ] && while read -r dependency; do
                [ -e "$root/installed/$dependency" ] && continue
                mkdir -p "$root/auto"; : > "$root/installed/$dependency"; : > "$root/auto/$dependency"
            done < "$root/depends/$name" ;;
        purge:*) rm -f "$root/installed/$name" "$root/auto/$name" ;;
    esac
done"#,
            );
            sandbox.fake(
                "dpkg-query",
                r#"for name; do :; done
if [ -e "$INAYOS_TEST_ROOT/installed/$name" ]; then printf 'install ok installed'; else
    printf 'dpkg-query: no packages found matching %s\n' "$name" >&2; exit 1; fi"#,
            );
            // No installed package depends on another, and none owns the running kernel.
            sandbox.fake("apt-cache", r#"printf '%s\nReverse Depends:\n' "$3""#);
            sandbox.fake(
                "dpkg",
                r#"[ "$1" = --print-architecture ] && echo amd64 || exit 1"#,
            );
        }
        sandbox
    }

    pub fn fake(&self, name: &str, script: &str) {
        program(&self.root.join("bin").join(name), script);
    }

    pub fn installed(&self, name: &str) -> bool {
        self.root.join("installed").join(name).exists()
    }

    pub fn calls(&self, pattern: &str) -> usize {
        fs::read_to_string(self.root.join("calls"))
            .unwrap_or_default()
            .matches(pattern)
            .count()
    }

    pub fn with<T>(&self, io: &dyn Interaction, action: impl FnOnce(&Context) -> T) -> T {
        self.with_mode(io, RunMode::Live, action)
    }

    /// Runs `action` with a context that tries a failed module again after each of `waits`.
    pub fn with_retry_waits<T>(
        &self,
        io: &dyn Interaction,
        waits: &'static [std::time::Duration],
        action: impl FnOnce(&Context) -> T,
    ) -> T {
        let state = RefCell::new(StateStore::open(&self.root.join("state")).unwrap());
        let ctx = Context::new(self.platform, &self.shell, &self.home, io, &state)
            .with_retry_waits(waits);
        action(&ctx)
    }

    pub fn with_mode<T>(
        &self,
        io: &dyn Interaction,
        mode: RunMode,
        action: impl FnOnce(&Context) -> T,
    ) -> T {
        let state = RefCell::new(StateStore::open(&self.root.join("state")).unwrap());
        let ctx =
            Context::new(self.platform, &self.shell, &self.home, io, &state).with_run_mode(mode);
        action(&ctx)
    }

    pub fn git_config(&self, key: &str) -> Option<String> {
        self.with(&Answers::new(None), |ctx| {
            Setting::GitConfig {
                key: key.to_owned(),
            }
            .read(ctx)
            .unwrap()
        })
    }
}

/// Writes a shell script at `path` and makes it executable. A child process writes it,
/// so this process never holds the script open for writing. A program that another test
/// thread starts meanwhile would inherit such a descriptor, and running the script would
/// then fail with "Text file busy".
pub fn program(path: &Path, script: &str) {
    let status = Command::new("/bin/sh")
        .args(["-c", r#"printf '%s\n' "$1" > "$2" && chmod 755 "$2""#, "sh"])
        .arg(format!("#!/bin/sh\n{script}"))
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success(), "could not write {}", path.display());
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The report of an install that left something undone.
pub fn incomplete(result: Result<(), InstallError>) -> InstallReport {
    match result {
        Err(InstallError::Incomplete(report)) => report,
        other => panic!("expected an incomplete install, got {other:?}"),
    }
}
