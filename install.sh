#!/usr/bin/env bash
# Installs the InayOS programs for this Linux platform and opens the setup program.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/inayayousfi/myconfig/main/install.sh | bash
#   curl -fsSL https://raw.githubusercontent.com/inayayousfi/myconfig/main/install.sh | bash -s -- arch
#   curl -fsSL https://raw.githubusercontent.com/inayayousfi/myconfig/main/install.sh | bash -s -- arch install
#
# The first argument may name the platform (arch, wsl, ubuntu). Every other argument goes to
# the setup program; with none, it opens its screen.
#
# On Arch, the programs come as the inayos package, which pacman installs. The other
# platforms get them in ~/.local/bin.

set -euo pipefail

RELEASE_URL="${INAYOS_RELEASE_URL:-https://github.com/inayayousfi/myconfig/releases/latest/download}"
PROGRAMS="${HOME}/.local/bin"

log() {
    printf '[inayos] %s\n' "$*" >&2
}

fail() {
    log "error: $*"
    exit 1
}

# Questions read from the terminal, because under `curl | bash` standard input is the script.
has_terminal() {
    { : </dev/tty; } 2>/dev/null
}

ask() {
    local answer
    printf '%s' "$1" >/dev/tty
    IFS= read -r answer </dev/tty
    printf '%s' "$answer"
}

normalize_platform() {
    case "$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')" in
        arch | arch-desktop | desktop | inayos) printf 'arch' ;;
        wsl | arch-wsl) printf 'wsl' ;;
        ubuntu | ubuntu-devbox | devbox) printf 'ubuntu' ;;
        *) return 1 ;;
    esac
}

detect_platform() {
    local id=""
    [ -r /etc/os-release ] && id="$(. /etc/os-release && printf '%s' "${ID:-}")"
    local kernel=""
    [ -r /proc/sys/kernel/osrelease ] && kernel="$(tr '[:upper:]' '[:lower:]' </proc/sys/kernel/osrelease)"
    if [ "$id" = arch ] && { [ -n "${WSL_DISTRO_NAME:-}" ] || [[ "$kernel" == *microsoft* ]] || [[ "$kernel" == *wsl* ]]; }; then
        printf 'wsl'
    elif [ "$id" = arch ]; then
        printf 'arch'
    elif [ "$id" = ubuntu ]; then
        printf 'ubuntu'
    fi
    return 0
}

choose_platform() {
    has_terminal || fail "could not detect the platform; pass one of: arch, wsl, ubuntu"
    while true; do
        local choice
        choice="$(ask $'Choose the platform:\n  1) InayOS desktop on Arch\n  2) Arch WSL\n  3) Ubuntu Devbox\nChoice (1-3): ')"
        case "$choice" in
            1)
                printf 'arch'
                return
                ;;
            2)
                printf 'wsl'
                return
                ;;
            3)
                printf 'ubuntu'
                return
                ;;
            *) printf 'Enter 1, 2 or 3.\n' >/dev/tty ;;
        esac
    done
}

# Downloads the release file $1 into the folder $2 and checks it against its published SHA-256.
download() {
    local asset="$1" folder="$2"
    log "Downloading ${asset}"
    curl -fsSL -o "${folder}/${asset}" "${RELEASE_URL}/${asset}" \
        || fail "could not download ${RELEASE_URL}/${asset}"
    curl -fsSL -o "${folder}/${asset}.sha256" "${RELEASE_URL}/${asset}.sha256" \
        || fail "could not download ${RELEASE_URL}/${asset}.sha256"
    (cd "$folder" && sha256sum --check --status "${asset}.sha256") \
        || fail "${asset} does not match its published SHA-256"
}

main() {
    [ "$(uname -s)" = Linux ] || fail "this script installs the Linux programs; on Windows use install.ps1"
    [ "$(uname -m)" = x86_64 ] || fail "only x86_64 programs are published"
    command -v curl >/dev/null || fail "curl is required"
    command -v sha256sum >/dev/null || fail "sha256sum is required"

    local platform=""
    if [ "$#" -gt 0 ] && platform="$(normalize_platform "$1")"; then
        shift
    else
        platform="$(detect_platform)"
        if [ -z "$platform" ]; then
            platform="$(choose_platform)"
        elif has_terminal; then
            case "$(ask "Detected platform: ${platform}. Is this correct? (Y/n): ")" in
                [Nn]*) platform="$(choose_platform)" ;;
            esac
        fi
    fi
    log "Platform: ${platform}"
    if ! has_terminal && [ "$#" -eq 0 ]; then
        fail "no terminal for the screen; pass a command such as: install"
    fi

    local folder setup program
    folder="$(mktemp -d)"
    trap 'rm -rf "$folder"' EXIT
    if [ "$platform" = arch ]; then
        local package="inayos-arch-x86_64.pkg.tar.zst"
        download "$package" "$folder"
        # pacman reads the file as another user, who cannot enter a private folder.
        chmod 755 "$folder"
        # A system that never read its package lists cannot find what the package needs.
        pacman -Si pacman >/dev/null 2>&1 || sudo pacman -Syu --noconfirm \
            || fail "pacman could not update the system"
        sudo pacman -U --noconfirm "${folder}/${package}" || fail "pacman could not install ${package}"
        setup=inayos-setup
    else
        local archive="inayos-${platform}-x86_64.tar.gz"
        download "$archive" "$folder"
        mkdir -p "$PROGRAMS" "${folder}/programs"
        tar -xzf "${folder}/${archive}" -C "${folder}/programs"
        for program in "${folder}"/programs/*; do
            install -m 0755 "$program" "${PROGRAMS}/${program##*/}.new"
            mv -f "${PROGRAMS}/${program##*/}.new" "${PROGRAMS}/${program##*/}"
        done
        setup="${PROGRAMS}/inayos-${platform}-setup"
    fi
    log "Installed ${setup}; run it again later as: ${setup##*/} verify, ${setup##*/} remove <module>"
    # exec replaces this shell, so the download folder goes before it.
    rm -rf "$folder"
    trap - EXIT

    if has_terminal; then
        exec "$setup" "$@" </dev/tty
    fi
    exec "$setup" "$@"
}

main "$@"
