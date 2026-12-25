#!/usr/bin/env bash
# Makes the macOS archive: one binary for Apple silicon and Intel, from the two that are
# already built.
#
#   packaging/macos/package.sh X.Y.Z OUTDIR
#
# Writes jsonbro-X.Y.Z-macos-universal.tar.gz to OUTDIR.
set -euo pipefail

usage="usage: $0 <version> <outdir>"
version=${1:?$usage}
mkdir -p "${2:?$usage}"
out=$(cd "$2" && pwd)
cd "$(dirname "$0")/../.."
target_dir=${CARGO_TARGET_DIR:-target}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

name=jsonbro-$version-macos-universal
mkdir "$work/$name"
lipo -create -output "$work/$name/jsonbro" "$target_dir"/{aarch64,x86_64}-apple-darwin/release/jsonbro
# Apple silicon runs nothing unsigned. This signature names no one.
codesign --force --sign - "$work/$name/jsonbro"
cp README.md LICENSE "$work/$name/"
# Without this, tar adds files that hold macOS's extra attributes.
COPYFILE_DISABLE=1 tar -C "$work" --uid 0 --gid 0 -czf "$out/$name.tar.gz" "$name"

ls -l "$out"
