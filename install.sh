#!/bin/sh
# Installs JSONBro for the terminal on macOS and Linux, for the current user, without sudo.
# Downloads it from its GitHub releases and checks its SHA-256:
#
#   curl -fsSL https://raw.githubusercontent.com/jsonbro-labs/tui/main/install.sh | sh
#
# Run with --help for the options.
set -eu

releases=https://github.com/jsonbro-labs/tui/releases
version=${JSONBRO_VERSION:-}
bin_dir=${JSONBRO_BIN_DIR:-$HOME/.local/bin}
uninstall=

usage() {
    cat <<EOF
Install JSONBro for the terminal from $releases

Usage: install.sh [--version X.Y.Z] [--bin-dir DIR] [--uninstall]

  --version X.Y.Z  Install this version instead of the latest one
  --bin-dir DIR    Where to put the command (default: ~/.local/bin)
  --uninstall      Remove the command, and keep your settings and history

Environment: JSONBRO_VERSION, JSONBRO_BIN_DIR, and JSONBRO_DOWNLOAD_URL for a copy of the
release's files somewhere else, which may be a file:// address
EOF
}

say() { printf 'jsonbro: %s\n' "$*"; }
die() {
    printf 'jsonbro: error: %s\n' "$*" >&2
    exit 1
}

# In a function, so that nothing runs if the download of this script is cut short.
main() {
    while [ $# -gt 0 ]; do
        case $1 in
        --uninstall) uninstall=1 ;;
        --version)
            [ $# -ge 2 ] || die "--version needs a value"
            version=$2
            shift
            ;;
        --bin-dir)
            [ $# -ge 2 ] || die "--bin-dir needs a value"
            bin_dir=$2
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *) die "unknown option '$1' (see --help)" ;;
        esac
        shift
    done
    version=${version#v}

    if [ -n "$uninstall" ]; then
        [ -e "$bin_dir/jsonbro" ] || die "there is no $bin_dir/jsonbro"
        rm -f "$bin_dir/jsonbro"
        say "removed $bin_dir/jsonbro, and kept your settings and history"
        exit 0
    fi

    os=$(uname -s)
    arch=$(uname -m)
    case $arch in
    x86_64 | amd64) arch=x86_64 ;;
    arm64 | aarch64) arch=aarch64 ;;
    *) die "there is no download for the processor '$arch'" ;;
    esac
    case $os in
    Linux) system=linux-$arch ;;
    Darwin) system=macos-universal ;;
    *) die "there is no download for '$os', only for macOS and Linux" ;;
    esac

    for tool in curl tar awk mktemp; do
        command -v "$tool" >/dev/null 2>&1 || die "'$tool' is required"
    done
    if [ -n "${JSONBRO_DOWNLOAD_URL:-}" ]; then
        base=$JSONBRO_DOWNLOAD_URL
    elif [ -n "$version" ]; then
        base=$releases/download/v$version
    else
        base=$releases/latest/download
    fi

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 1' INT TERM

    # The list of checksums also tells the name of the file, which has the version in it.
    curl -fsSL -o "$tmp/SHA256SUMS" "$base/SHA256SUMS" || die "cannot download $base/SHA256SUMS"
    line=$(awk -v end="-$system.tar.gz" '
        { sub(/^[*]/, "", $2) }
        index($2, "jsonbro-") == 1 && substr($2, length($2) - length(end) + 1) == end { print $1, $2; exit }
    ' "$tmp/SHA256SUMS")
    [ -n "$line" ] || die "that release has no file for $os on $arch"
    expected=${line%% *}
    asset=${line#* }

    say "downloading $asset"
    curl -fSL --progress-bar -o "$tmp/$asset" "$base/$asset" || die "cannot download $base/$asset"
    if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum "$tmp/$asset")
    elif command -v shasum >/dev/null 2>&1; then
        actual=$(shasum -a 256 "$tmp/$asset")
    else
        die "sha256sum or shasum is required, to check the download"
    fi
    [ "${actual%% *}" = "$expected" ] || die "$asset is not what the release lists: its checksum differs"

    # Moved into place last, so that a command that is running or fails to copy stays whole.
    tar -xzf "$tmp/$asset" -C "$tmp"
    mkdir -p "$bin_dir"
    cp "$tmp/${asset%.tar.gz}/jsonbro" "$bin_dir/jsonbro.new"
    chmod 755 "$bin_dir/jsonbro.new"
    mv -f "$bin_dir/jsonbro.new" "$bin_dir/jsonbro"
    say "installed $("$bin_dir/jsonbro" --version) as $bin_dir/jsonbro"

    found=$(command -v jsonbro || true)
    case $found in
    "$bin_dir/jsonbro") ;;
    "") say "to run it from anywhere, add this to your shell's settings: export PATH=\"$bin_dir:\$PATH\"" ;;
    *) say "note that 'jsonbro' runs another copy, $found, which comes first in your PATH" ;;
    esac
}

main "$@"
