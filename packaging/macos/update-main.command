#!/bin/bash
# Opt-in local Mac builds of the fork. Never touch the developer's checkout.
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
app=/Applications/FigCraft.app
repo=https://github.com/HerveWabo/figcraft.git
cache="$HOME/Library/Caches/FigCraft/main-build"
mkdir -p "$cache"
if ! /usr/bin/shlock -p "$$" -f "$cache/lock"; then
    echo "Another update is in progress."
    exit 1
fi
trap 'rm -f "$cache/lock"' EXIT
trap 'echo "Update failed. Check the error above." >&2' ERR
echo "Checking HerveWabo/figcraft main…"
revision=$(git ls-remote --exit-code "$repo" refs/heads/main | cut -f1)
[[ "$revision" =~ ^[0-9a-f]{40}$ ]]
if [[ $(cat "$app/Contents/Resources/main-revision" 2>/dev/null || true) == "$revision" ]]; then
    echo "Already up to date at $revision."
    exit 0
fi
echo "Latest commit: $revision"
echo "https://github.com/HerveWabo/figcraft/commit/$revision"
[[ ${1:-} != --check ]] || exit 0
read -r -p "Build and install this commit locally? [y/N] " answer
[[ "$answer" == y || "$answer" == Y ]] || exit 0
work=$(mktemp -d "$cache/run.XXXXXXXX")
trap 'rm -rf "$work"; rm -f "$cache/lock"' EXIT
git clone --quiet --depth 1 --single-branch --branch main "$repo" "$work/source"
cd "$work/source"
if [[ $(git rev-parse HEAD) != "$revision" ]]; then
    echo "Another push arrived. Check again to review the new commit."
    exit 1
fi
export CARGO_TARGET_DIR="$cache/target"
# Link one executable at a time on memory-constrained Macs.
cargo build --release --locked -p figcraft
cargo build --release --locked -p figcraft-cli
build="$CARGO_TARGET_DIR/release"
[[ -d "$app" && ! -L "$app" ]]
stage=$(mktemp -d /Applications/.figcraft-update.XXXXXXXX)
trap 'rm -rf "$work" "$stage"; rm -f "$cache/lock"' EXIT
next="$stage/FigCraft.app"
ditto "$app" "$next"
install -m 755 "$build/figcraft" "$next/Contents/MacOS/FigCraft"
install -m 755 "$build/figcraft-cli" "$next/Contents/MacOS/figcraft-cli"
install -m 755 packaging/macos/update-main.command "$next/Contents/Resources/update-main.command"
echo "$revision" > "$next/Contents/Resources/main-revision"
codesign --force --sign - "$next"
codesign --verify --strict "$next"
backup="$HOME/Library/Application Support/FigCraft/Backups"
mkdir -p "$backup"
previous=$(mktemp -d "$backup/build.XXXXXXXX")/FigCraft.app
echo "Backup: $previous"
mv "$app" "$previous"
if ! mv "$next" "$app"; then
    mv "$previous" "$app"
    exit 1
fi
echo "Installed $revision. Save your work, quit FigCraft and reopen it to use this build."
