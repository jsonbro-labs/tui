#!/usr/bin/env bash
# The steps of the release workflow that are more than one command.
#
#   packaging/release.sh check          prints the version, once Cargo.toml and CHANGELOG.md
#                                       agree on it, and the tag too if one was pushed. A tag
#                                       also needs CI to have passed on its commit
#   packaging/release.sh notes          prints the text of the release
#   packaging/release.sh publish DIST   the GitHub release of the tag, with the files in DIST
#
# `publish`, and `check` for a tag, need GitHub Actions and GH_TOKEN.
set -euo pipefail

usage="usage: $0 check|notes|publish [dist]"
action=${1:?$usage}
dist=${2:-}
[ -z "$dist" ] || dist=$(realpath "$dist")
cd "$(dirname "$0")/.."

fail() {
    echo "::error::$*" >&2
    exit 1
}

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
tag=
[ "${GITHUB_REF_TYPE:-}" != tag ] || tag=$GITHUB_REF_NAME
[ -z "$tag" ] || [ "$tag" = "v$version" ] ||
    fail "the tag is $tag, but Cargo.toml has version $version, so it must be v$version"

# From the version's heading to the next one, or to the links at the end.
changes=$(awk -v heading="## [$version]" '
    index($0, heading) == 1 { found = 1; next }
    found && (/^## / || /^\[[^]]*\]: /) { exit }
    found { print }
' CHANGELOG.md)
[ -n "${changes//[[:space:]]/}" ] || fail "CHANGELOG.md has no text under \"## [$version]\""

# Waits for the run for the push that brought this commit to develop or main.
ci_passed() {
    local results
    for _ in $(seq 80); do
        results=$(gh run list --workflow ci.yml --commit "$GITHUB_SHA" --json status,conclusion \
            --jq '.[] | if .status == "completed" then .conclusion else "running" end')
        case $results in
        *success*) return ;;
        *running* | "") echo "waiting for CI on $GITHUB_SHA" >&2 ;;
        *) fail "CI did not pass on $GITHUB_SHA" ;;
        esac
        sleep 15
    done
    fail "no finished CI run for $GITHUB_SHA: tag a commit that was pushed to main"
}

notes() {
    printf '%s\n\n' "$changes"
    sed "s|@VERSION@|$version|g" packaging/release-notes.md
}

case $action in
check)
    [ -z "$tag" ] || ci_passed
    echo "$version"
    ;;
notes) notes ;;
publish)
    [ -n "$dist" ] || { echo "$usage" >&2; exit 2; }
    [ -n "$tag" ] || fail "publish needs a tag"
    (cd "$dist" && sha256sum -- * >"$RUNNER_TEMP/SHA256SUMS" && mv "$RUNNER_TEMP/SHA256SUMS" . && cat SHA256SUMS)
    notes >"$RUNNER_TEMP/notes.md"
    flags=()
    [[ "$version" != *-* ]] || flags=(--prerelease)
    gh release create "$tag" "$dist"/* --verify-tag --title "$tag" \
        --notes-file "$RUNNER_TEMP/notes.md" "${flags[@]}"
    ;;
*) echo "$usage" >&2; exit 2 ;;
esac
