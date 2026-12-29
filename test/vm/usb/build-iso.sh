#!/bin/bash
# Builds the InayOS USB stick image inside the Arch build guest. It runs as root.
#
#   build-iso.sh <overlay> <installer> <rollback> <system-binary> <repository> <osk-url> <iso> <agent-config>
#
# <agent-config> is the repository's ai package, which gives the live user the same agent
# instructions, skills and Claude Code settings as an installed system.
# <repository> is the local InayOS pacman repository that the xtask built on the host, from
# which the installer installs the inayos and inayos-keyring packages into the new system.
# <system-binary> is the inayos-setup program those packages hold, with which the installer lists
# the modules of the profile.
# The profile is archiso's releng profile with the overlay copied over it: every overlay file
# replaces or adds the file at the same path, except packages.x86_64, whose lines are appended
# to releng's list. The finished image is written to <iso>.
set -euo pipefail

overlay=$1
installer=$2
rollback=$3
system_binary=$4
repository=$5
osk_url=$6
iso=$7
agent_config=$8

# mkarchiso needs several GB of work space, more than the /tmp memory file system holds.
build=/var/tmp/inayos-usb
profile=$build/profile
releng=/usr/share/archiso/configs/releng

echo "==> Upgrading the build guest and installing archiso"
pacman -Syu --noconfirm --needed archiso

rm -rf "$build"
mkdir -p "$build"
echo "==> Assembling the profile from $releng and the overlay"
cp -r --preserve=mode,timestamps,links "$releng" "$profile"
cp "$profile/packages.x86_64" "$build/releng-packages.x86_64"
# Files from the guest user's copy of the overlay belong to root in the profile.
cp -rT --preserve=mode,timestamps,links "$overlay" "$profile"
if [[ -f $overlay/packages.x86_64 ]]; then
    cat "$build/releng-packages.x86_64" "$overlay/packages.x86_64" >"$profile/packages.x86_64"
fi

echo "==> Logging each firmware file the kernel loads, for the drivers module"
# The drivers module installs the packages that hold the firmware files that the stick's
# kernel loaded. The kernel names each one only with this debug option, and the larger log
# buffer keeps those lines from the start of the boot for dmesg.
mapfile -t entries < <(grep -rl 'archisosearchuuid=' "$profile/efiboot" "$profile/grub" "$profile/syslinux")
if ((${#entries[@]} == 0)); then
    echo "error: no boot entry of the profile names archisosearchuuid" >&2
    exit 1
fi
sed -i 's/archisosearchuuid=%ARCHISO_UUID%/& firmware_class.dyndbg=+p log_buf_len=4M/' "${entries[@]}"

echo "==> Placing the installer binaries and the InayOS repository"
install -D -m 755 "$installer" "$profile/airootfs/usr/local/bin/inayos-installer-iso"
install -D -m 755 "$rollback" "$profile/airootfs/usr/local/bin/inayos-rollback"
install -D -m 755 "$system_binary" "$profile/airootfs/usr/local/lib/inayos/inayos-setup"
if [[ ! -f $repository/inayos.db ]]; then
    echo "error: $repository holds no inayos.db" >&2
    exit 1
fi
mkdir -p "$profile/airootfs/usr/local/lib/inayos/repo"
cp --dereference "$repository"/* "$profile/airootfs/usr/local/lib/inayos/repo/"

echo "==> Adding Axidev OSK from $osk_url"
curl --fail --location --show-error --silent --proto '=https' --output "$build/axidev-osk.tar.gz" "$osk_url"
mkdir -p "$profile/airootfs/opt"
tar -xzf "$build/axidev-osk.tar.gz" -C "$profile/airootfs/opt" --no-same-owner
if [[ ! -x $profile/airootfs/opt/axidev-osk/bin/axidev-osk ]]; then
    echo "error: the Axidev OSK release has no axidev-osk/bin/axidev-osk" >&2
    exit 1
fi

# The live user's files go into airootfs/home/live, which mkarchiso gives to the live user.
live_home=$profile/airootfs/home/live

echo "==> Adding Claude Code with Anthropic's installer"
# The installer keeps the binary in ~/.local/share/claude and links ~/.local/bin/claude to it,
# as on an installed system. It runs in a throwaway home, and the link is made again relative
# so that it holds in the live system.
claude_home=$build/claude-home
mkdir -p "$claude_home"
curl --fail --location --show-error --silent --proto '=https' --output "$build/claude-install.sh" https://claude.ai/install.sh
# The script runs as root, which the installer refuses unless told that root is meant.
HOME=$claude_home CLAUDE_INSTALL_ALLOW_SUDO=1 bash "$build/claude-install.sh"
claude_binary=$(readlink -f "$claude_home/.local/bin/claude")
claude_version=$(basename "$claude_binary")
mkdir -p "$live_home/.local/share/claude/versions" "$live_home/.local/bin"
install -m 755 "$claude_binary" "$live_home/.local/share/claude/versions/$claude_version"
ln -s "../share/claude/versions/$claude_version" "$live_home/.local/bin/claude"
"$live_home/.local/bin/claude" --version

echo "==> Adding pi with npm"
pacman -S --noconfirm --needed nodejs npm
npm install --global --prefix "$profile/airootfs/usr/local" @earendil-works/pi-coding-agent
if [[ ! -x $profile/airootfs/usr/local/bin/pi ]]; then
    echo "error: the pi package installed no bin/pi" >&2
    exit 1
fi

echo "==> Adding the agent configuration from $agent_config"
# The same links as the agent-config module makes: Claude Code reads each skill through
# ~/.claude/skills, and pi reads the shared instructions through ~/.pi/agent/AGENTS.md.
cp -rT "$agent_config/.agents" "$live_home/.agents"
cp -rT "$agent_config/.claude" "$live_home/.claude"
mkdir -p "$live_home/.claude/skills" "$live_home/.pi/agent"
for skill in "$live_home"/.agents/skills/*/; do
    name=$(basename "$skill")
    ln -s "../../.agents/skills/$name" "$live_home/.claude/skills/$name"
done
ln -s ../../.agents/AGENTS.md "$live_home/.pi/agent/AGENTS.md"

echo "==> Keeping the agents' programs executable"
# mkarchiso gives every airootfs file mode 644 unless profiledef.sh names it, so each
# executable file of the agents gets its line there.
(
    cd "$profile/airootfs"
    find home/live/.local/share/claude home/live/.agents home/live/.claude usr/local/lib/node_modules \
        -type f -perm -u+x -print0 \
        | while IFS= read -r -d '' file; do
            case $file in
                home/live/*) owner=1000:1000 ;;
                *) owner=0:0 ;;
            esac
            printf 'file_permissions+=([%q]="%s:755")\n' "/$file" "$owner"
        done
) >>"$profile/profiledef.sh"
grep -c '^file_permissions+=(\[/home/live/.local/share/claude' "$profile/profiledef.sh"

echo "==> Running mkarchiso"
mkarchiso -v -w "$build/work" -o "$build/out" "$profile"
shopt -s nullglob
built=("$build"/out/*.iso)
if [[ ${#built[@]} -ne 1 ]]; then
    echo "error: mkarchiso wrote ${#built[@]} images to $build/out, not one" >&2
    exit 1
fi
mv "${built[0]}" "$iso"
chmod 644 "$iso"
echo "==> The image is $iso"
