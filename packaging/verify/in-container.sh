#!/usr/bin/env bash
# Run by linux-packages.sh as root in a fresh container, with the repository at /repo and the
# packages at /dist. Installs this distribution's package, then uses it, the AppImage and what
# install.sh installs as an ordinary user, and removes them.
set -euo pipefail

arch=$(uname -m)
# shellcheck source=/dev/null
. /etc/os-release
echo "== $PRETTY_NAME, $arch"

case " $ID ${ID_LIKE:-} " in
*" rhel "* | *" fedora "*)
    install() { dnf install -y -q --setopt=install_weak_deps=False "$@"; }
    remove() { dnf remove -y -q "$@"; }
    kind=rpm tools=(python3 tar gzip shadow-utils util-linux)
    ;;
*suse*)
    install() { zypper -n -q install --no-recommends --allow-unsigned-rpm "$@"; }
    remove() { zypper -n -q remove "$@"; }
    kind=rpm tools=(python3 tar gzip curl gawk shadow util-linux)
    ;;
*" debian "*)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    install() { apt-get install -y -qq --no-install-recommends "$@"; }
    remove() { apt-get remove -y -qq "$@"; }
    kind=deb tools=(python3 curl)
    ;;
*) echo "::error::no steps for $ID" >&2; exit 1 ;;
esac

step() { printf '\n== %s\n' "$*"; }
as_user() { runuser -u tester -- "$@"; }
# The one file in /dist that matches.
package() {
    local found
    mapfile -t found < <(compgen -G "/dist/$1")
    [ "${#found[@]}" = 1 ] || { echo "::error::expected one $1 in /dist" >&2; exit 1; }
    echo "${found[0]}"
}
# Uses the command as the user: its version, a file, two files, and a document from a pipe.
use() {
    local examples=/repo/examples
    as_user "$@" --version
    as_user python3 /repo/packaging/verify/open.py "Valid JSON" "$@" $examples/order.json </dev/null
    as_user python3 /repo/packaging/verify/open.py "differences" "$@" $examples/order.json $examples/order-shipped.json </dev/null
    as_user python3 /repo/packaging/verify/open.py "Repaired" "$@" <$examples/needs-repair.json
}

case $kind in
rpm) file=$(package "jsonbro-*.$arch.rpm") ;;
deb) file=$(package "jsonbro_*_$(dpkg --print-architecture).deb") ;;
esac

# Before the tools, so that it has to bring all it needs.
step "$(basename "$file")"
install "$file"
install "${tools[@]}"
useradd -m tester
cd /home/tester
use /usr/bin/jsonbro
remove jsonbro
[ ! -e /usr/bin/jsonbro ]

step "The AppImage"
# Containers cannot mount it, so it unpacks itself each time.
as_user cp "$(package "jsonbro-*-linux-$arch.AppImage")" /home/tester/jsonbro.AppImage
use env APPIMAGE_EXTRACT_AND_RUN=1 /home/tester/jsonbro.AppImage

step "install.sh"
mkdir -p /srv/release
cp /dist/* /srv/release/
(cd /srv/release && sha256sum -- * >/tmp/sums && mv /tmp/sums SHA256SUMS)
chmod -R a+rX /srv/release
as_user env HOME=/home/tester JSONBRO_DOWNLOAD_URL=file:///srv/release sh /repo/install.sh
use /home/tester/.local/bin/jsonbro
as_user env HOME=/home/tester sh /repo/install.sh --uninstall
[ ! -e /home/tester/.local/bin/jsonbro ]

echo "== everything passed on $PRETTY_NAME"
