# Boot rescue

This document describes the boot rescue of the InayOS desktop profile: the `boot-rescue` module, `crates/modules/src/boot_rescue.rs`, with its files in `dotfiles/assets/boot-rescue`.

The boot rescue watches the screen from the start of the boot until the shutdown. When a desktop dies, it brings the login screen back. When no login screen comes up, at boot or later, it opens Claude Code on tty9 with the system's context, so the person can repair the system without typing commands, and a shell when Claude ends or cannot run. The person who installs the module runs sudo without a password, which lets Claude repair the system from that console.

## The module

The module needs `base` and `kde-plasma`, which installs and enables `plasmalogin.service`. It comes after `boot-guard` in the profile. Its footprint holds `curl` and `networkmanager`, whose `nm-online` the program runs.

### Install

Install:

1. installs `curl` and `networkmanager`;
2. reads the user's name with `id -un`;
3. checks the sudo rule for that user with `visudo -cqf -`, and fails before writing anything when visudo refuses it, because a sudoers file that sudo cannot parse stops every later sudo;
4. writes the files of `dotfiles/assets/boot-rescue` under `/`, the program with mode 0755 and the unit with mode 0644;
5. writes `/etc/inayos-boot-rescue.conf`, which holds `RESCUE_USER=<user>`, with mode 0644;
6. writes `/etc/sudoers.d/20-inayos-boot-rescue`, which holds `<user> ALL=(ALL:ALL) NOPASSWD: ALL`, with mode 0440;
7. enables `inayos-boot-rescue.service`. It does not start it, so it runs from the next boot.

Every write is recorded, so `remove` deletes the files and disables the service.

### Verify

`verify` fails when `curl` or `networkmanager` is missing, when a file of `dotfiles/assets/boot-rescue` differs from the repository copy, when the configuration or the sudo rule does not name the current user, or when the service is not enabled.

## The service

`/etc/systemd/system/inayos-boot-rescue.service` runs `/usr/local/libexec/inayos-boot-rescue watch` as root. It has no default dependencies and is wanted by `sysinit.target`, `emergency.target` and `rescue.target`, so it starts at the beginning of the boot and also runs when the boot falls into emergency or rescue mode. `IgnoreOnIsolate=yes` keeps it running when systemd isolates one of those targets.

While a graphical session of `seat0` shows something, the program sleeps until the process behind that screen ends, without checking anything meanwhile. That process is the greeter's window for the login screen and KWin for a Plasma desktop. For another desktop, it is the leader of the session. A KWin started inside the desktop does not count.

While no session shows anything, the program checks every two seconds:

- When `emergency.target` or `rescue.target` is active, it opens the console at once.
- When the last screen's session is still open 5 seconds after its screen stopped, it ends that session, and plasmalogin then shows the login screen. This is what happens when a program stops the user's `systemd --user`: the desktop stops, but `startplasma-wayland` keeps the session open. KWin's own restart after a crash takes less than 5 seconds, so it keeps its session. When `systemd --user` is stopping, the program first kills what is left of it, because a login during that time gets no desktop. Otherwise it leaves `systemd --user` alone.
- When `plasmalogin.service` has failed, it restarts it.
- When `plasmalogin.service` has been active for 30 seconds without a screen, it ends the sessions that show nothing and restarts it. The seconds add up over screens that stay up for less than 30 seconds, so a login screen that keeps crashing counts too.
- While `plasmalogin.service` is activating, reloading or deactivating, which a restart goes through, it waits for the next check.
- When no job is left and `plasmalogin.service` is inactive, nothing will start the login screen any more, so it opens the console. Stopping `plasmalogin.service` by hand does this too.
- When jobs still wait and `plasmalogin.service` is inactive 120 seconds after the program started, after its last restart of `plasmalogin.service` or after the last screen stopped, the system is stuck, so it opens the console. The program starts when the initramfs hands over, so the time spent in the initramfs, such as typing a recovery key, does not count.

After three restarts of `plasmalogin.service`, the next failure opens the console instead of a fourth restart. A screen that stays up for 30 seconds sets the count back to zero. Ten seconds into each wait, the program switches to tty9 and writes how many restarts it did and what comes next. It switches back when a screen comes up. The program writes each action to the journal.

`inayos-boot-rescue rescue [REASON]` opens the console at once. It tests the console on a running system. With the reason `test`, the prompt forbids Claude to restart or change anything, because the person's desktop is running on another console: `sudo systemd-run --unit=inayos-boot-rescue-test /usr/local/libexec/inayos-boot-rescue rescue test`, then `sudo pkill -t tty9` closes it. `runuser` opens a logind session for the console's programs, so stopping the unit leaves them running.

Once open, the console stays open, also when a login screen comes up later.

## The console

The console opens on tty9 and switches the screen to it. It gives up the switch after 5 seconds, because a display server that hangs while it holds its console can refuse it.

It first writes `/run/inayos-boot-rescue/context.md`. The file holds the reason, the restarts already done, `systemctl is-system-running`, the failed units, the waiting jobs, the sessions, the journal of `plasmalogin.service` and `bootvine.service` for this boot, the warnings and errors of this boot, `bootvine health`, the latest package changes from `/var/log/pacman.log`, and the kernel command line.

The console runs as `RESCUE_USER` from `/etc/inayos-boot-rescue.conf`, the user the sudo rule names. When that user does not exist, the console runs `login`.

In rescue mode, which does not start NetworkManager, it starts NetworkManager without waiting for the start. In emergency mode it leaves NetworkManager alone, because starting it pulls in `sysinit.target`, which ends emergency mode and retries the failed mounts. It then waits up to 60 seconds for the network. When `~/.local/bin/claude` exists and `https://api.anthropic.com` answers, it starts Claude Code with `--dangerously-skip-permissions` and a prompt that gives the reason and points to the context file. Claude runs in `~/.local/state/inayos-boot-rescue`, which `claude-config-helper trust` marks as trusted when the helper exists, so the person's home stays untrusted.

Claude also runs with `--remote-control "Boot rescue"`, so its session appears under that name in claude.ai/code and in the Claude app. The person answers it from there, because without an on-screen keyboard they cannot type on the console. The prompt asks Claude to send the person a notification when it has a tool for that. Remote Control needs the user's Claude login to be valid.

When Claude cannot run, or each time it ends, Ctrl-C included, the console prints what happened, the start of the context and the command that brings the desktop back, then opens the user's login shell. Ctrl-C during the wait for the network opens that shell too. When the login shell fails within 3 seconds, a plain bash that reads no configuration takes its place. In emergency mode the network is usually down, so the console usually opens the shell. When the shell ends, the console tries Claude again.

The kernel hangs tty9 up when the program that owns it ends, so the console opens tty9 again for each program it runs.

The console cannot help with a failure before the system's own root file system starts, such as a missing root disk or a broken initramfs, because the program lives on that file system. The return to the previous system covers those failures (see `docs/boot-loader.md`). A changed system that lands in emergency mode restarts after 20 seconds, console or not.
