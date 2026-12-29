# Boot guard

This document describes the boot guard of the InayOS desktop profile: the `boot-guard` module, `crates/modules/src/boot_guard.rs`, with its files in `dotfiles/assets/boot-guard`, and the guard program `inayos-boot-guard`, which the `inayos` package installs with its pacman hook (see `docs/repository.md`).

The guard checks the files that start the machine after each update of them, and writes the two entries that systemd-boot starts: the current system, and the previous system, as it was before the last update. `docs/boot-loader.md` describes when each one starts.

## The module

The module needs `inayos-repository`, `boot-loader` and `snapshots`, and `secure-boot` when the run includes it. The guard comes only from the `inayos` package, so on a running system without that package the module runs only once `inayos-repository` can install it, which needs a binary that carries the release key and a release that holds the repository. It comes after `boot-loader`, `secure-boot` and `bootvine` in the profile, so its first check sees the signed files and the rebuilt initramfs.

### Install

Install first looks for the systemd-boot that the boot-loader module sets up. Without it, a running system skips the module with a note, and an installer-mode run fails.

It then:

1. installs the `inayos` package and `libnotify`, which provides `notify-send`;
2. checks that `/usr/bin/inayos-boot-guard` is executable and that the package's hook is in place, and fails before writing anything when either is missing;
3. writes its files under `/`, each a recorded write;
4. enables `inayos-boot-guard.service`, `inayos-boot-guard-confirm.service` and the user unit `inayos-boot-guard-notify.path`, and starts the path unit when a graphical session runs;
5. runs `inayos-boot-guard check-update` once, so the entries and the record exist before the first boot. It records the folder `/var/lib/inayos-boot-guard` first, so remove deletes it.

### Files

The `inayos` package installs the hook, from `packaging/inayos`:

- `/usr/share/libalpm/hooks/zzz-inayos-boot-guard.hook` runs `inayos-boot-guard check-update --changed` after every transaction that upgrades a package, or that installs or removes a kernel, a file under `/boot`, systemd-boot's package files, the mkinitcpio configuration, `sbctl`, `snapper` or the guard itself, so an update of the `inayos` package checks the boot files with the new guard. It also has every trigger of `90-mkinitcpio-install.hook`, which rebuilds the initramfs: its paths, such as firmware, DKMS sources, systemd and udev, and an install of the `mkinitcpio` package. Its name sorts after `90-mkinitcpio-install.hook` and sbctl's `zz-sbctl.hook`, so the guard checks the rebuilt initramfs and the new signatures. The guard exits with 0 when a check fails, so the hook never aborts the transaction. The hook runs the guard only while `/var/lib/inayos-boot-guard` exists, which this module creates: before that, the boot files the guard checks may not exist yet, as during the install of the packages that precede systemd-boot. It also skips the transaction that removes the guard.

The module writes the units, from `dotfiles/assets/boot-guard`:

- `/etc/systemd/system/inayos-boot-guard.service` runs `inayos-boot-guard check-boot` once at each boot.
- `/etc/systemd/system/inayos-boot-guard-confirm.service` runs `inayos-wait-for-screen` while systemd-boot counts the tries of this start. `boot-complete.target` requires it, so `systemd-bless-boot` keeps the changed system only once it succeeded. When it fails, the machine restarts.
- `/etc/systemd/system/fwupd.service.d/inayos-boot-guard.conf` runs `inayos-before-firmware-update` when fwupd stops after it changed what the TPM measures in PCR 7. When fwupd starts, the drop-in saves a checksum of the Secure Boot variables `PK`, `KEK`, `db` and `dbx` in `/run/inayos-boot-guard-fwupd`. When fwupd stops, the guard runs if that checksum changed, if the record is missing, or if a UEFI capsule waits on the EFI partition (`/efi/EFI/*/fw/fwupd-*.cap`), which the firmware applies at the next boot. fwupd also starts for queries, such as Plasma Discover's at login and the daily metadata refresh; those change nothing, so they add no TPM slot bound to no PCR, which would open the disk under any boot chain. The `+` prefix runs both commands with full privileges outside fwupd's sandbox, because the guard changes the LUKS headers. fwupd stops when it has been idle for a while and at shutdown, so the slots are in place before the next boot.
- `/etc/systemd/user/inayos-boot-guard-notify.path` starts `inayos-boot-guard-notify.service` while `/var/lib/inayos-boot-guard/failed` exists. It is wanted by `graphical-session.target`, so the notification has a desktop to show on.
- `/etc/systemd/user/inayos-boot-guard-notify.service` shows a critical desktop notification with the output of `inayos-boot-guard status`. It then stays active until the failed file is gone, so the path unit does not start it again in a loop, and the next failure notifies again.

### Verify

`verify` fails when the `inayos` package or `libnotify` is missing, when the guard or the hook is missing, when a file differs from the repository copy, when one of the units is not enabled, when the current system has no entry, or when the record says that the last check failed. The failure then lists the guard's failures.

### Remove

`remove` disables the units, deletes the files and `/var/lib/inayos-boot-guard`, and uninstalls `libnotify` when install added it. The `inayos` package stays while the `inayos-repository` module needs it. The entries stay, so the machine keeps starting, but a later kernel update no longer reaches them.

## The guard programs

The guard is four small programs, apart from `inayos-setup`, so a kernel update never depends on a large program working. Their logic is the library `crates/guard`, and `apps/boot-guard`, `apps/wait-for-screen`, `apps/before-firmware-update` and `apps/recovery-key` are the command lines around it. They are built for `x86_64-unknown-linux-musl` and have no interface and no network access. Every program they run and every file they read or write goes through the library's `System` trait, so its tests run against a fake machine.

### Commands

| Command | Run by | Exit status |
| --- | --- | --- |
| `inayos-boot-guard check-update [--changed]` | root, from the pacman hook after an upgrade or a transaction that touches the boot files | 0 when it recorded a result, failed checks included; 3 when it could not write an entry or the record |
| `inayos-boot-guard check-boot` | root, from `inayos-boot-guard.service` at each boot | 0 when the check passed, 1 when it failed, 3 when it could not record the result |
| `inayos-wait-for-screen` | root, from `inayos-boot-guard-confirm.service` | 0 once a login screen or a desktop has stayed up for 10 seconds, 1 when none did within 3 minutes |
| `inayos-before-firmware-update` | root, before a firmware update and before the secure-boot module changes the Secure Boot keys | 0 when every encrypted volume has a temporary TPM2 slot, or the system is not encrypted; 1 when a volume has none; 3 when it could not record the result |
| `inayos-recovery-key` | root, by hand, when a failure says no TPM2 slot opens a volume | 0 when every volume opens with a TPM2 slot afterwards and the boot check passed, or the system is not encrypted; 1 when it refused or a step failed; 3 when it could not read the key, write the key file or record the result |
| `inayos-boot-guard status` | anyone | 0 when the last recorded results passed, 1 when one failed or no check has run |

Wrong arguments exit with 2. Failures go to standard error, one per line and prefixed with the name of the program, so pacman shows them. The changes the commands make to the encrypted volumes go there too.

Every command except `status` holds an exclusive lock on `/run/inayos-boot-guard.lock` while it runs, so no command acts on TPM2 slots or a record that another one is changing. A command that finds the lock taken waits for it.

### Encrypted systems

The guard treats the system as encrypted when `/etc/crypttab.initramfs` exists. Each of its lines names a LUKS2 volume by its mapper name and its device, such as `system UUID=<luks uuid>`, and the guard runs the LUKS tools on that device's link under `/dev/disk`.

systemd-boot starts InayOS from the unified kernel image `EFI/inayos/normal.efi` on the EFI system partition, which holds the kernel, the initramfs and the kernel options. The kernels and boot images in `/boot` stay on the Btrfs root, so each snapshot holds its own.

Each volume opens with a TPM2 slot bound to PCR 7, the Secure Boot state, or with the recovery key. A temporary slot is a TPM2 slot bound to no PCR: the TPM opens the volume whatever the machine booted. The installer leaves one for the first boot, and `inayos-before-firmware-update` adds one before an update that changes PCR 7.

The guard reads the slots from `cryptsetup luksDump --dump-json-metadata <device>`. A slot is a token of type `systemd-tpm2` whose `keyslots` names its key slot. Its `tpm2-pcrs` list is `[7]` for the normal slot and `[]` for a temporary one. The guard leaves alone any TPM2 slot with a PIN, a pcrlock policy or a signed PCR policy, and any slot that is not a TPM2 slot, such as the recovery key.

### check-update

When `/proc/cmdline` holds `systemd.volatile=overlay`, the system started from a snapshot, and `/boot` and `/.snapshots` show that snapshot instead of the system subvolume. The command then checks nothing, leaves the entries, the record and the failed file as they are, and exits with 0.

Otherwise it reads what starts the machine:

- systemd-boot, on the first of `/efi`, `/boot/efi` and `/boot` that holds `loader/loader.conf`;
- the kernel in `/boot`, the signed one of `docs/kernel.md` before Arch's `linux`, with its `initramfs-<name>.img`;
- the kernel options in `/etc/kernel/cmdline`;
- on an encrypted system, the unified kernel image `EFI/inayos/normal.efi` instead of the kernel.

It then checks:

- **Signatures.** The files checked are systemd-boot and the kernel, or on an encrypted system the unified kernel image. The signed kernel and its systemd-boot pass when `sbverify` finds CachyOS's signature on them. The rest is for the machine's own signatures. The check runs when Secure Boot is on, or when the machine has its signing key `/var/lib/sbctl/keys/db/db.key` and `sbctl status --json` reports the firmware out of Setup Mode, which is the state right after the keys are enrolled and before the next boot. Secure Boot is on when the last byte of `/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c` is 1. Each EFI binary and each kernel goes through their own `sbctl verify --json --disable-landlock <file>`. Landlock is off because it hides files outside the EFI system partition that sbctl's database does not list. A file passes when sbctl reports `"is_signed": 1`.
- **Boot images.** The kernel version comes from the kernel image's x86 boot header. `lsinitcpio` lists each boot image, and the image passes when it holds a kernel module file (`.ko`, compressed or not) under `usr/lib/modules/<version>/`.
- **Root disk.** On a system that is not encrypted, the `root=` of the kernel options names a disk that exists: its link under `/dev/disk/by-uuid`, `by-label`, `by-partuuid` or `by-partlabel`, or a `blkid` lookup. On an encrypted system, the `root=` of `/etc/kernel/cmdline` and that of the image's own kernel options are `/dev/mapper/<name>`, with `<name>` a volume of `/etc/crypttab.initramfs`.
- **Unified kernel image.** On an encrypted system, the image is a PE file with a `.linux`, a `.cmdline` and an `.initrd` section. The guard reads the sections from the PE section table itself. The kernel version comes from the `.linux` section's boot header. The `.initrd` section goes to `/run/inayos-boot-guard/initrd.img` for the time `lsinitcpio` lists it, and passes when it holds a module of that version.
- **systemd-boot.** It exists.

It then puts what the entries start on the EFI system partition, and writes the entries in `loader/entries`:

- `inayos.conf` starts the current system. A changed system gets two tries, in the name `inayos+2.conf`. The system changed when the text of its entry did, or when the command got `--changed`: an upgrade of the graphics driver alone can leave no screen. An unchanged one keeps the name it has. A system that fails a check gets no try, `inayos+0.conf`, so the previous system starts. When no previous system can start, the name has no count, because a system that restarts by itself would then restart for ever.
- `inayos-previous.conf` starts the newest snapper "pre" snapshot that can start. While the current system has not started once, the entry keeps the snapshot it names, because a snapshot taken since then holds a system that nobody saw working. The guard reads snapper's `info.xml` files in `/.snapshots`, not snapper's output. A snapshot can start when its `/boot` holds a kernel and its boot image, the boot image holds that kernel's modules, and, when signatures are checked, its kernel is signed. On an encrypted system the snapshot's kernel signature is not checked, because the entry starts an image the guard signs. A snapshot that fails these checks is left out and named on standard error, and it never counts as a failure of the current system.

On a system that is not encrypted, the files are copies in `EFI/inayos/boot`. A copy's name holds part of its SHA-256 sum, so an entry never names a kernel and an initramfs that do not belong together. The guard deletes the copies that no entry names. The previous system has the snapshot as its root, with `rootflags=subvol=@snapshots/<n>/snapshot systemd.volatile=overlay rw`: it runs on an overlay in memory, and what it changes outside home is gone at the next start.

On an encrypted system, the previous system starts from the unified kernel image `EFI/inayos/previous.efi`, which the guard builds from the snapshot with `ukify`, and signs when signatures are checked. It takes its place by a rename, so the entry never loads a half-built image. When the `root=` of `/etc/kernel/cmdline` is not a volume of `/etc/crypttab.initramfs`, the image gets the options that this system started with.

After writing the entries, it marks the entry's snapshot important with `snapper --no-dbus -c root modify --userdata important=yes <n>`. Snapper's number cleanup then counts it against `NUMBER_LIMIT_IMPORTANT` instead of `NUMBER_LIMIT`, so the snapshots of later transactions do not delete it as soon. A failure to mark it is printed and is not a failed check.

Then it records the result.

### check-boot

A system started from a snapshot, whose `/proc/cmdline` holds `systemd.volatile=overlay`, is not checked and its volumes are left alone. The result says that the previous system started, so the desktop shows it. On a normal entry:

- `/sys/kernel/security/lockdown` must read `[none]`, because lockdown turns off hibernation, unless the kernel options ask for lockdown. A kernel without that file has no lockdown support and passes.
- On an encrypted system, each volume with a temporary slot is bound to PCR 7 again.
- On an encrypted system, at least one TPM2 slot must open each volume.

The new PCR 7 slot opens the volume only in the Secure Boot state of this boot. When the machine has its signing key and Secure Boot is off, the boot does not have the state the machine was set up with. The guard then leaves the slots as they are and records a failure.

When `inayos-before-firmware-update` ran during this boot, its temporary slots protect an update that has not changed PCR 7 yet. The guard compares the `boot_id` of the `firmware` result with `/proc/sys/kernel/random/boot_id`, and when they match it leaves the slots as they are and records a note.

Otherwise, for each volume with a temporary slot, in this order:

1. `systemd-cryptenroll --unlock-tpm2-device=auto --tpm2-device=auto --tpm2-pcrs=7 <device>` enrolls a new slot. systemd-cryptenroll tries each TPM2 slot in turn to unlock the volume, so the temporary slot unlocks it when PCR 7 changed.
2. The LUKS2 header must hold a new token bound to PCR 7.
3. `cryptsetup open --test-passphrase --token-only --token-id <token> <device>` must open the volume with that token alone.
4. `systemd-cryptenroll --wipe-slot=<slots> <device>` wipes the temporary slot and every earlier PCR 7 slot, which a changed PCR 7 makes useless.

When a step fails, the volume keeps every slot it had, so the temporary slot still opens it at the next boot, and the next `check-boot` tries again.

Then the guard tests each of its TPM2 slots with `cryptsetup open --test-passphrase --token-only --token-id <token> <device>`. A cleared TPM, or a PCR 7 change made without `inayos-before-firmware-update`, leaves slots that no longer open the volume. When no TPM2 slot opens a volume, the initramfs asks for the recovery key at every start, so the guard records a failure that names `sudo inayos-recovery-key`.

The result records each change, each note, and the TPM2 slots of each volume, with the slots that do not open it marked. On a normal boot of an encrypted system, a `firmware` result from an earlier boot leaves the record: this boot used its temporary slots, or the boot result says why they stay.

### inayos-recovery-key

On each volume that no TPM2 slot opens, `inayos-recovery-key` binds the TPM to PCR 7 again with the recovery key. It asks for the key once with `systemd-ask-password` and keeps it in `/run/inayos-boot-guard/recovery-key`, mode 600, while it works. For each such volume it runs `systemd-cryptenroll --unlock-key-file=<file> --tpm2-device=auto --tpm2-pcrs=7 --wipe-slot=<dead slots> <device>`. systemd-cryptenroll wipes the dead slots only after the new slot is in, and never the new slot. The guard then removes the key file and runs `check-boot`, which tests the new slots and records the result with the changes.

It asks nothing and changes nothing on a system started from a snapshot, when Secure Boot is off while sbctl holds the machine's keys, or when every volume already opens with a TPM2 slot.

### inayos-before-firmware-update

A firmware update and a change to the Secure Boot keys or databases change PCR 7, so the PCR 7 slot no longer opens the volumes at the next boot. Before such a change, the command adds a temporary slot to each volume of `/etc/crypttab.initramfs` that has none, with `systemd-cryptenroll --unlock-tpm2-device=auto --tpm2-device=auto --tpm2-pcrs= <device>`, and checks that the header holds the new token. The next normal boot's `check-boot` binds the volume to PCR 7 again and removes the temporary slot. Until then, the TPM opens the volumes whatever the machine boots.

On a system that is not encrypted it does nothing, records nothing, and exits with 0.

### The record

`/var/lib/inayos-boot-guard/status.json`, readable by every user, holds the last result of each checking command and their sum:

```json
{
  "time": "2026-11-19T10:00:00Z",
  "passed": false,
  "failures": ["/boot/initramfs-linux.img holds no kernel modules of 7.3.4-arch1-2, the version of /boot/vmlinuz-linux"],
  "update": { "time": "2026-11-19T10:00:00Z", "passed": false, "failures": ["..."], "previous_system_default": true },
  "boot": {
    "time": "2026-11-19T09:58:00Z", "passed": true, "failures": [],
    "tpm": ["system: TPM2 slot 2 bound to PCR 7", "home: TPM2 slot 2 bound to PCR 7"],
    "changes": ["system: enrolled TPM2 slot 2 bound to PCR 7", "system: wiped the replaced TPM2 slots 1", "..."]
  },
  "firmware": { "time": "2026-11-18T17:00:00Z", "passed": true, "failures": [], "tpm": ["..."], "changes": ["system: added temporary TPM2 slot 1 bound to no PCR", "..."], "boot_id": "..." }
}
```

Times are UTC. `previous_system_default`, in the `check-update` result only, says whether the previous system starts next. `inayos-boot-guard status` states it after a failure. `tpm`, `changes` and `notes` exist on an encrypted system only. `tpm` holds one line per volume with its TPM2 slots after the command, `changes` one line per slot the command enrolled or wiped, and `notes` what it left alone on purpose. `firmware` holds the last `inayos-before-firmware-update` with the `boot_id` of its boot, until a normal boot after it runs `check-boot`. `inayos-boot-guard status` prints the changes, the notes and the slots under each result.

The top-level `failures` lists the failures of `check-update`, then those of `check-boot`, then those of `inayos-before-firmware-update`. A record that cannot be read is replaced at the next check.

`/var/lib/inayos-boot-guard/failed` exists while the top-level `passed` is false. Every command that records a result creates or removes it to match.
