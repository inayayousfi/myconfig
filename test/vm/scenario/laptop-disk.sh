#!/bin/bash
# Builds a disk like the laptop's on the live USB system, as root. The laptop is a Lenovo with an
# AMD processor that runs CachyOS: a GPT disk with a 2 GiB EFI partition mounted at /boot and one
# ext4 partition that holds the system, a hibernation swap file at its top and the home folders.
# The EFI partition holds the CachyOS kernel and initramfs, the AMD microcode, rEFInd with the
# configuration that myconfig left, refind_linux.conf with its backups, and Lenovo's BIOS
# self-healing image in EFI/Lenovo/BIOS, which the firmware reads back and nothing may change.
#
# The home folder of <user> has uid and gid <id>. The checksums of its test files, relative to
# /home, go to <checksums>, those of the files on the EFI partition that the install must keep,
# relative to the partition's top, go to <efi-checksums>, and the filesystem UUID of the EFI
# partition goes to <efi-uuid>.
#
#   laptop-disk.sh <device> <user> <id> <checksums> <efi-uuid> <efi-checksums>
set -euo pipefail

device=$1
user=$2
id=$3
checksums=$4
efi_uuid=$5
efi_checksums=$6
root=/mnt

echo "==> Partitioning $device"
sgdisk --zap-all "$device"
sgdisk -n 1:0:+2G -t 1:EF00 -c 1:EFI -n 2:0:0 -t 2:8300 -c 2:arch "$device"
udevadm settle
efi=$(lsblk -nrpo NAME "$device" | sed -n 2p)
system=$(lsblk -nrpo NAME "$device" | sed -n 3p)
mkfs.fat -F 32 -n EFI "$efi"
blkid -s UUID -o value "$efi" >"$efi_uuid"
mkfs.ext4 -F -L arch "$system"
mount "$system" "$root"
mount --mkdir "$efi" "$root/boot"

echo "==> Installing an Arch base system"
# The live system fills pacman's keyring at boot; starting the unit waits until it has.
systemctl start pacman-init.service
pacman -Sy --noconfirm
pacstrap -K "$root" base linux amd-ucode refind efibootmgr
genfstab -U "$root" >>"$root/etc/fstab"

echo "==> Naming the kernel as CachyOS does"
# The laptop runs linux-cachyos, which only CachyOS's repositories hold, and has no fallback image.
mv "$root/boot/vmlinuz-linux" "$root/boot/vmlinuz-linux-cachyos"
mv "$root/boot/initramfs-linux.img" "$root/boot/initramfs-linux-cachyos.img"
rm -f "$root/boot/initramfs-linux-fallback.img"

echo "==> A hibernation swap file at the top of the ext4 partition"
mkswap --size 1G --file "$root/swapfile"
offset=$(filefrag -v "$root/swapfile" | awk '$1 == "0:" { sub(/\.\.$/, "", $4); print $4 }')
root_uuid=$(blkid -s UUID -o value "$system")

echo "==> rEFInd as myconfig left it"
arch-chroot "$root" refind-install
refind=$root/boot/EFI/refind
mkdir -p "$refind/themes/black-pink"
printf '# Managed by setup-config: rEFInd global overrides\nenable_mouse true\n' >"$refind/managed.conf"
printf 'banner themes/black-pink/banner.png\n' >"$refind/themes/black-pink/theme.conf"
head -c 64K /dev/urandom >"$refind/themes/black-pink/banner.png"
cp "$refind/refind.conf" "$refind/refind.conf.pre-blacknpink"
cat >>"$refind/refind.conf" <<'CONF'
timeout 20
use_nvram false
extra_kernel_version_strings "linux-hardened,linux-rt-lts,linux-zen,linux-lts,linux-rt,linux",linux-cachyos-bore,linux-cachyos-lts,linux-cachyos-bmq
# BEGIN MYCONFIG REFIND
include managed.conf
include themes/black-pink/theme.conf
# END MYCONFIG REFIND
CONF
options="rw root=UUID=$root_uuid resume=UUID=$root_uuid resume_offset=$offset"
printf '"Boot with standard options"    "quiet %s efi_pstore.pstore_disable=0"\n"Boot to single-user mode"    "%s single"\n' \
    "$options" "$options" >"$root/boot/refind_linux.conf"
cp "$root/boot/refind_linux.conf" "$root/boot/refind_linux.conf.pre-hibernate"
cp "$root/boot/refind_linux.conf" "$root/boot/refind_linux.conf.pre-pstore"

echo "==> Lenovo's BIOS self-healing image"
mkdir -p "$root/boot/EFI/Lenovo/BIOS" "$root/boot/EFI/tools"
head -c 32M /dev/urandom >"$root/boot/EFI/Lenovo/BIOS/SelfHealing.fd"
(cd "$root/boot" && sha256sum EFI/Lenovo/BIOS/SelfHealing.fd) >"$efi_checksums"
arch-chroot "$root" groupadd -g "$id" "$user"
arch-chroot "$root" useradd -m -u "$id" -g "$id" "$user"

echo "==> Writing the test files into /home/$user"
files=$root/home/$user/Documents/inayos-test
mkdir -p "$files/nested/deeper" "$root/home/$user/Pictures/inayos-test"
printf 'a note kept across the install\n' >"$files/note.txt"
printf 'a name with spaces\n' >"$files/with spaces.txt"
head -c 16M /dev/urandom >"$files/nested/random.bin"
head -c 1M /dev/urandom >"$files/nested/deeper/small.bin"
head -c 4M /dev/urandom >"$root/home/$user/Pictures/inayos-test/photo.raw"
arch-chroot "$root" chown -R "$user:$user" "/home/$user"
(
    cd "$root/home"
    find "$user/Documents/inayos-test" "$user/Pictures/inayos-test" -type f -print0 \
        | sort -z | xargs -0 sha256sum
) >"$checksums"

echo "==> The old system's boot files on the EFI partition"
find "$root/boot" | sort
efibootmgr
umount -R "$root"
