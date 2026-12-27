# Runs CachyOS's eac-status, which its package cachyos-settings holds, without installing
# that package. Runs as root. The output goes to /tmp/eac-status.txt.
set -euo pipefail

pacman -Sddw --noconfirm cachyos/cachyos-settings
file=$(pacman -Sddp --print-format %f cachyos/cachyos-settings)
bsdtar -xOf "/var/cache/pacman/pkg/$file" usr/bin/eac-status > /tmp/eac-status
pacman -S --needed --noconfirm tpm2-tools
# It exits with 1 when a check fails: the scenario reads which one.
bash /tmp/eac-status > /tmp/eac-status.txt 2>&1 || true
chmod 644 /tmp/eac-status.txt
