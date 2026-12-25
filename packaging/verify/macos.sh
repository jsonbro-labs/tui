#!/usr/bin/env bash
# Installs the macOS archive with install.sh into a temporary folder and uses it there.
#
#   packaging/verify/macos.sh X.Y.Z DIST
set -euo pipefail

usage="usage: $0 <version> <dist>"
version=${1:?$usage}
dist=$(cd "${2:?$usage}" && pwd)
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir "$work/release"
cp "$dist"/jsonbro-*-macos-universal.tar.gz "$work/release/"
(cd "$work/release" && shasum -a 256 -- *.tar.gz >SHA256SUMS)
export JSONBRO_DOWNLOAD_URL="file://$work/release" JSONBRO_BIN_DIR="$work/bin"
sh install.sh

jsonbro=$work/bin/jsonbro
lipo "$jsonbro" -verify_arch arm64 x86_64
codesign --verify --strict "$jsonbro"
[ "$("$jsonbro" --version)" = "jsonbro $version" ]
open() { python3 packaging/verify/open.py "$@"; }
run=("$jsonbro" --no-config --no-history)
open "Valid JSON" "${run[@]}" examples/order.json </dev/null
open "differences" "${run[@]}" examples/order.json examples/order-shipped.json </dev/null
open "Repaired" "${run[@]}" <examples/needs-repair.json

sh install.sh --uninstall
[ ! -e "$jsonbro" ]
echo "everything passed on macOS $(sw_vers -productVersion)"
