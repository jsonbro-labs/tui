#!/usr/bin/env bash
# Installs the Linux packages the way a person would, in a container per distribution, and
# uses them there (in-container.sh). The containers run at the same time, and what they print
# comes one after another.
#
#   packaging/verify/linux-packages.sh DIST [IMAGE...]
#
# DIST holds the packages for this machine's architecture. Needs Docker.
set -euo pipefail

dist=$(realpath "${1:?usage: $0 <dist> [image...]}")
shift
root=$(cd "$(dirname "$0")/../.." && pwd)
[ $# -gt 0 ] || set -- rockylinux:9 fedora:latest opensuse/tumbleweed debian:12

logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT
pids=()
for image in "$@"; do
    docker run --rm -v "$root:/repo:ro" -v "$dist:/dist:ro" "$image" \
        bash /repo/packaging/verify/in-container.sh >"$logs/${#pids[@]}" 2>&1 &
    pids+=($!)
done

status=0
i=0
for image in "$@"; do
    if wait "${pids[$i]}"; then
        echo "::group::OK: $image"
        cat "$logs/$i"
        echo "::endgroup::"
    else
        cat "$logs/$i"
        echo "::error::the packages failed on $image"
        status=1
    fi
    i=$((i + 1))
done
exit $status
