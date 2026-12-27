#!/bin/bash
# Leaves a system that passes the guard's checks and does not start, as root on the installed
# system. It adds a file to the initramfs with the mkinitcpio drop-in <drop-in> and reinstalls
# the installed kernel package, so the guard gives the changed system new tries. Then it puts
# a program that stops at once in the place of the systemd that the initramfs hands over to.
# Files change after the guard's check in no real update: this stands for any fault that only
# a start shows.
#
#   break-start.sh <drop-in>
set -euo pipefail

dropin=$1

mkdir -p "$(dirname "$dropin")"
printf '%s\n' 'FILES+=(/etc/hostname)' >"$dropin"

# The kernel of the system, Arch's or the signed one.
kernel=$(pacman -Qq linux-cachyos-eac 2>/dev/null || echo linux)
package=$(find /var/cache/pacman/pkg -name "$kernel-$(pacman -Q "$kernel" | cut -d' ' -f2)-x86_64*.pkg.tar.zst" | head -n 1)
if [[ -n $package ]]; then
    pacman -U --noconfirm "$package"
else
    pacman -S --noconfirm "$kernel"
fi
mv /usr/lib/systemd/systemd /usr/lib/systemd/systemd.taken-away
cp /usr/bin/false /usr/lib/systemd/systemd
sync
