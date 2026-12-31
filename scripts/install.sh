#!/bin/sh
# Installs Poker for the current user from the latest release:
#
#     curl -fsSL https://github.com/ljahier/pokernight/releases/latest/download/install.sh | sh
#
# macOS: Poker.app goes to ~/Applications. Files fetched with curl are not
# quarantined, so Gatekeeper lets the unsigned app open with a double click.
# Linux: the AppImage goes to ~/.local/bin/poker, with a menu entry.
#
# POKER_RELEASE_URL overrides where the files come from, for instance
# file:///path/to/target/dist to try a local build.

set -eu

base="${POKER_RELEASE_URL:-https://github.com/ljahier/pokernight/releases/latest/download}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT INT TERM

fail() {
    echo "poker: $1" >&2
    exit 1
}

fetch() {
    curl -fsSL "$base/$1" -o "$work/$1" || fail "could not download $1 from $base"
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    else
        shasum -a 256 "$1" | cut -d ' ' -f 1
    fi
}

# Checks a downloaded file against the release's checksums.
verify() {
    expected="$(awk -v name="$1" '$2 == name || $2 == "*" name { print $1 }' "$work/SHA256SUMS")"
    [ -n "$expected" ] || fail "no checksum for $1"
    [ "$(sha256 "$work/$1")" = "$expected" ] || fail "$1 is corrupted, try again"
}

fetch SHA256SUMS

case "$(uname -s)" in
Darwin)
    archive=Poker-macos.tar.gz
    fetch "$archive"
    verify "$archive"
    mkdir -p "$HOME/Applications"
    rm -rf "$HOME/Applications/Poker.app"
    tar -xzf "$work/$archive" -C "$HOME/Applications"
    # In case the archive was fetched another way before.
    xattr -dr com.apple.quarantine "$HOME/Applications/Poker.app" 2>/dev/null || true
    echo "Poker is installed in ~/Applications: open it from Launchpad or Spotlight."
    ;;
Linux)
    case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) fail "no build for $(uname -m)" ;;
    esac
    image="Poker-linux-$arch.AppImage"
    fetch "$image"
    verify "$image"
    fetch poker.png
    verify poker.png
    bin="$HOME/.local/bin"
    share="${XDG_DATA_HOME:-$HOME/.local/share}"
    mkdir -p "$bin" "$share/applications" "$share/icons/hicolor/512x512/apps"
    install -m 755 "$work/$image" "$bin/poker.AppImage"
    install -m 644 "$work/poker.png" "$share/icons/hicolor/512x512/apps/poker.png"
    # An AppImage mounts itself with FUSE; without it, it unpacks itself
    # at each launch instead.
    if command -v fusermount >/dev/null 2>&1 || command -v fusermount3 >/dev/null 2>&1; then
        launch="exec \"$bin/poker.AppImage\" \"\$@\""
    else
        launch="APPIMAGE_EXTRACT_AND_RUN=1 exec \"$bin/poker.AppImage\" \"\$@\""
    fi
    printf '#!/bin/sh\n%s\n' "$launch" >"$bin/poker"
    chmod 755 "$bin/poker"
    cat >"$share/applications/poker.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Poker
Comment=Texas Hold'em against the computer or with friends
Exec=$bin/poker
Icon=poker
Categories=Game;CardGame;
Terminal=false
EOF
    echo "Poker is installed: find it in your applications menu, or run ~/.local/bin/poker."
    ;;
*)
    fail "no build for $(uname -s)"
    ;;
esac
