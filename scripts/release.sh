#!/bin/sh
# Builds the release files of the current platform into target/dist, with
# install.sh and the checksums of everything there:
#
# - macOS: Poker.app for Apple Silicon and Intel in one binary, signed ad hoc
#   (free, and required to run on Apple Silicon), as Poker-macos.tar.gz for
#   install.sh and Poker-macos.dmg for a manual install.
# - Linux: Poker-linux-<arch>.AppImage and the icon for the menu entry.
#
# Needs cargo-packager: cargo install cargo-packager --locked

set -eu

cd "$(dirname "$0")/.."
dist=target/dist
bundles=target/packager
mkdir -p "$dist"
rm -rf "$bundles"

cargo run --release --example icon -- target/icon

case "$(uname -s)" in
Darwin)
    # cargo-packager takes the binary of this target from this folder.
    universal=target/universal-apple-darwin/release
    for target in aarch64-apple-darwin x86_64-apple-darwin; do
        rustup target add "$target"
        cargo build --release --target "$target"
    done
    mkdir -p "$universal"
    lipo -create -output "$universal/poker" \
        target/aarch64-apple-darwin/release/poker \
        target/x86_64-apple-darwin/release/poker
    cargo packager --release --target universal-apple-darwin --formats app --out-dir "$bundles"
    codesign --force --deep --sign - "$bundles/Poker.app"
    tar -C "$bundles" -czf "$dist/Poker-macos.tar.gz" Poker.app
    # The disk image shows the app beside a link to Applications.
    staging="$bundles/dmg"
    mkdir -p "$staging"
    cp -R "$bundles/Poker.app" "$staging/"
    ln -s /Applications "$staging/Applications"
    hdiutil create -quiet -volname Poker -srcfolder "$staging" -ov -format UDZO "$dist/Poker-macos.dmg"
    ;;
Linux)
    cargo build --release
    # linuxdeploy is itself an AppImage, which may run without FUSE.
    APPIMAGE_EXTRACT_AND_RUN=1 cargo packager --release --formats appimage --out-dir "$bundles"
    cp "$bundles"/*.AppImage "$dist/Poker-linux-$(uname -m).AppImage"
    cp target/icon/icon_512x512.png "$dist/poker.png"
    ;;
*)
    echo "release: no bundle for $(uname -s)" >&2
    exit 1
    ;;
esac

cp scripts/install.sh "$dist/install.sh"
(
    cd "$dist"
    rm -f SHA256SUMS
    sums="$(for file in *; do shasum -a 256 "$file"; done)"
    printf '%s\n' "$sums" >SHA256SUMS
)
echo "release: files in $dist"
