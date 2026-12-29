#!/bin/sh
# Stages a release's Mac exe where the scripts look for it:
# R/bin/<version>/universal-apple-darwin/ holds chatq-overlay, both
# architectures in one file, mode 0755, ad hoc signed, and its
# THIRD-PARTY-NOTICES.html. It is a Mac's only overlay. chatq-cli, the
# console program the chat* commands run (native/overlay/cli), is staged the
# same way, in bin/<version>/ and bin/current/. A file
# of its own, not a branch of stage.ps1: that one's locked-file and
# set-aside work is Windows'. native/SPEC.md 4.7.
#
#   sh native/stage-mac.sh [--root R] [--target-dir D] [--no-build] [--watcher]
#                          [--require-notices]
#
# - The version is the loader's on disk, R/Chat-Session-Agent-Mk5.ps1.
# - Unless --no-build, the exe is built from the checkout this script sits in
#   (not R): native/overlay (chatq-overlay and chatq-cli), release, --locked, both Apple targets, into D
#   (native/target by default), with the home folder's path remapped as
#   stage.ps1 remaps it. cargo runs inside native/, for its pinned toolchain.
#   Built for macOS 11.0 and later (MACOSX_DEPLOYMENT_TARGET), whatever the
#   Mac it is built on.
# - Each universal file is signed after lipo, as native/SPEC.md 4.7 asks.
# - --watcher stages the same file as chatqd too, in bin/<version>/ and
#   bin/current/. Without it no chatqd: a runnable one there takes over the
#   queue.
# - Each name is asked its version before anything is copied.
# - Each copy is made beside its target and moved over it: a running exe
#   keeps its old file, and no half copy is ever found.
# - The notices are native/notices.ps1's, where pwsh and cargo-about are;
#   without them the build says so and goes on, unless --require-notices,
#   which CI passes: what ships owes them (.github/workflows/build.yml).
#
# It is pure ASCII, with LF line ends (.gitattributes).

set -eu

die() {
    printf 'stage-mac: %s\n' "$1" >&2
    exit 1
}

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
repo=$(CDPATH='' cd -- "$here/.." && pwd)
root=$repo
target_dir=$here/target
build=1
watcher=0
require=0
while [ $# -gt 0 ]; do
    case $1 in
        --root) [ $# -gt 1 ] || die '--root needs a folder'; root=$2; shift 2 ;;
        --target-dir) [ $# -gt 1 ] || die '--target-dir needs a folder'; target_dir=$2; shift 2 ;;
        --no-build) build=0; shift ;;
        --watcher) watcher=1; shift ;;
        --require-notices) require=1; shift ;;
        *) die "unknown argument $1" ;;
    esac
done

[ "$(uname -s)" = Darwin ] || die 'macOS only: Windows stages with native/stage.ps1'

# absolute, as cargo runs from native/ and not from here
root=$(CDPATH='' cd -- "$root" 2>/dev/null && pwd) || die "no folder at --root"
mkdir -p -- "$target_dir"
target_dir=$(CDPATH='' cd -- "$target_dir" && pwd)

loader=$root/Chat-Session-Agent-Mk5.ps1
[ -f "$loader" ] || die "no loader at $loader - is --root a checkout?"
v=$(LC_ALL=C tr '\r' '\n' < "$loader" |
    LC_ALL=C sed -n 's/^[$]script:ChatVersion = '\''\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)'\''.*/\1/p' |
    head -n 1)
[ -n "$v" ] || die "no \$script:ChatVersion in $loader"

target=universal-apple-darwin
arm=aarch64-apple-darwin
intel=x86_64-apple-darwin
out=$target_dir/$target/release
exe=$out/chatq-overlay
cli=$out/chatq-cli
notices=THIRD-PARTY-NOTICES.html
mkdir -p -- "$out"

if [ "$build" = 1 ]; then
    # The paths of a crate's sources are in its panic messages, so in the
    # exe. A TOML string: \ and " escaped.
    toml() { printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'; }
    remap=$target_dir/remap-mac.toml
    flags="\"--remap-path-prefix=$(toml "$HOME")=~\", \"--remap-path-prefix=$(toml "$repo")=.\""
    printf '[target.%s]\nrustflags = [%s]\n[target.%s]\nrustflags = [%s]\n' \
        "$arm" "$flags" "$intel" "$flags" > "$remap"
    (
        cd -- "$repo/native"
        export MACOSX_DEPLOYMENT_TARGET=11.0
        cargo build --release --locked --manifest-path overlay/Cargo.toml \
            -p chatq-overlay -p chatq-cli \
            --target "$arm" --target "$intel" --target-dir "$target_dir" --config "$remap"
    ) || die 'cargo build failed'
    # a part of an older build, or one that fails below, is not left to stage
    rm -f -- "$out/$notices"
    about=$repo/data/tools/cargo-about/bin/cargo-about
    [ -x "$about" ] || about=$(command -v cargo-about || true)
    if [ -n "$about" ] && command -v pwsh >/dev/null 2>&1; then
        pwsh -NoProfile -File "$here/notices.ps1" -Out "$out/$notices" -CargoAbout "$about" ||
            die 'the notices were not written'
    else
        echo 'stage-mac: no notices - they need pwsh and cargo-about'
    fi
fi

if [ "$require" = 1 ] && [ ! -f "$out/$notices" ]; then
    die "no $notices in $out - they need pwsh and cargo-about"
fi

for name in chatq-overlay chatq-cli; do
    for arch in "$arm" "$intel"; do
        [ -f "$target_dir/$arch/release/$name" ] || die "no build at $target_dir/$arch/release/$name"
    done
    one=$out/$name
    rm -f -- "$one"
    lipo -create -output "$one" "$target_dir/$arm/release/$name" "$target_dir/$intel/release/$name"
    codesign --force --sign - "$one"
    codesign --verify --strict "$one"
    chmod 755 "$one"
    if [ "$build" = 1 ] && LC_ALL=C grep -qF -- "$HOME/" "$one"; then
        die "$name holds a path under $HOME, which names the user - see $remap"
    fi
    said=$("$one" --version) || die "$one gave no version"
    [ "$said" = "$name $v" ] || die "$one is not $name $v (said '$said') - build it again"
done
if [ "$watcher" = 1 ]; then
    rm -f -- "$out/chatqd"
    cp -- "$exe" "$out/chatqd"
    said=$("$out/chatqd" version --root "$root") || die "$out/chatqd is not chatqd $v - build it again"
    [ "$said" = "chatqd $v $target" ] || die "$out/chatqd is not chatqd $v (said '$said') - build it again"
fi

# put <file> <folder> <mode>
put() {
    mkdir -p -- "$2"
    name=$(basename -- "$1")
    cp -- "$1" "$2/.$name.new.$$"
    chmod "$3" "$2/.$name.new.$$"
    mv -f -- "$2/.$name.new.$$" "$2/$name"
    echo "staged $2/$name"
}

bin=$root/bin/$v/$target
if [ "$watcher" = 1 ]; then
    # the stable copy first, as stage.ps1: the launcher takes it first
    put "$out/chatqd" "$root/bin/current/$target" 755
    put "$out/chatqd" "$bin" 755
fi
# the stable copy first, as the launcher takes it first
put "$cli" "$root/bin/current/$target" 755
put "$cli" "$bin" 755
put "$exe" "$bin" 755
if [ -f "$out/$notices" ]; then put "$out/$notices" "$bin" 644; fi
