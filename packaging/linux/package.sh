#!/usr/bin/env bash
# Makes the Linux packages from a static binary that is already built. Needs dpkg-deb,
# mksquashfs, curl and cargo-generate-rpm, whose settings are in Cargo.toml.
#
#   packaging/linux/package.sh X.Y.Z <arch>-unknown-linux-musl OUTDIR
#
# Writes to OUTDIR:
#   jsonbro-X.Y.Z-linux-<arch>.tar.gz
#   jsonbro-X.Y.Z-linux-<arch>.AppImage
#   jsonbro-X.Y.Z-1.<arch>.rpm
#   jsonbro_X.Y.Z_<arch>.deb
#
# The binary needs no library, so each installs on any distribution of its kind.
set -euo pipefail

usage="usage: $0 <version> <target> <outdir>"
version=${1:?$usage} target=${2:?$usage}
mkdir -p "${3:?$usage}"
out=$(realpath "$3")
cd "$(dirname "$0")/../.."
arch=${target%%-*}
# What an AppImage starts with: it mounts the rest and runs it. Pinned, and checked below.
runtime_release=20251108
case $arch in
x86_64)
    deb_arch=amd64
    runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
    ;;
aarch64)
    deb_arch=arm64
    runtime_sha256=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
    ;;
*) echo "no packages for $arch" >&2; exit 1 ;;
esac
target_dir=${CARGO_TARGET_DIR:-target}
binary=$target_dir/$target/release/jsonbro
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# In the versions of both package formats '~' sorts a pre-release before its release.
package_version=${version//-/\~}

name=jsonbro-$version-linux-$arch
install -D -m 755 "$binary" "$work/$name/jsonbro"
install -m 644 README.md LICENSE "$work/$name/"
tar -C "$work" --owner=0 --group=0 --numeric-owner -czf "$out/$name.tar.gz" "$name"

app=$work/AppDir
install -D -m 755 "$binary" "$app/usr/bin/jsonbro"
install -D -m 644 LICENSE "$app/usr/share/licenses/jsonbro/LICENSE"
install -m 644 packaging/linux/jsonbro.desktop packaging/linux/jsonbro.png "$app/"
ln -s usr/bin/jsonbro "$app/AppRun"
ln -s jsonbro.png "$app/.DirIcon"
curl -fsSL --retry 3 -o "$work/runtime" \
    "https://github.com/AppImage/type2-runtime/releases/download/$runtime_release/runtime-$arch"
echo "$runtime_sha256  $work/runtime" | sha256sum --check --quiet
mksquashfs "$app" "$work/app.squashfs" -root-owned -noappend -quiet -no-progress -comp zstd
cat "$work/runtime" "$work/app.squashfs" >"$out/$name.AppImage"
chmod 755 "$out/$name.AppImage"

cargo generate-rpm --target "$target" --target-dir "$target_dir" \
    --set-metadata "version = \"$package_version\"" -o "$out/jsonbro-$version-1.$arch.rpm"

install -D -m 755 "$binary" "$work/deb/usr/bin/jsonbro"
install -D -m 644 LICENSE "$work/deb/usr/share/doc/jsonbro/copyright"
mkdir "$work/deb/DEBIAN"
cat >"$work/deb/DEBIAN/control" <<CONTROL
Package: jsonbro
Version: $package_version
Architecture: $deb_arch
Maintainer: jsonbro-labs
Installed-Size: $(du -sk "$work/deb/usr" | cut -f 1)
Section: utils
Priority: optional
Homepage: https://github.com/jsonbro-labs/tui
Description: Format, picture and compare JSON in your terminal, even when it is broken
CONTROL
dpkg-deb --root-owner-group -Zxz -b "$work/deb" "$out/jsonbro_${version}_$deb_arch.deb"

ls -l "$out"
