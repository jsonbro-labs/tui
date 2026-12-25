# Releasing

A release is a tag, `v` and the version in `Cargo.toml`. Once it is pushed it never moves. A
mistake is fixed by the next version.

## What a release contains

`<arch>` is `x86_64` or `aarch64`, which a `.deb` calls `amd64` and `arm64`.

| File | For |
|---|---|
| `jsonbro-X.Y.Z-linux-<arch>.tar.gz` | Any Linux. What `install.sh` installs there |
| `jsonbro-X.Y.Z-linux-<arch>.AppImage` | Any Linux, as one file to run |
| `jsonbro-X.Y.Z-1.<arch>.rpm` | Fedora, RHEL, openSUSE and others with `.rpm` |
| `jsonbro_X.Y.Z_<arch>.deb` | Debian, Ubuntu and others with `.deb` |
| `jsonbro-X.Y.Z-macos-universal.tar.gz` | macOS 11 or newer, Apple silicon and Intel. What `install.sh` installs there |
| `SHA256SUMS` | Checking the others, which `install.sh` does |

On Linux they all hold the same static binary, linked to musl. It needs no library, so it
doesn't matter how old the distribution is.

## Making a release

1. In `CHANGELOG.md`, move what is under **Unreleased** to a heading with the new version and
   date, and update the links at the end. This text becomes the GitHub release, followed by
   [how to install it](../packaging/release-notes.md).
2. Set `version` in `Cargo.toml` and run `cargo check`, which updates `Cargo.lock`. Then read
   the text of the release:

   ```sh
   packaging/release.sh notes
   ```

3. Commit to `develop` as `chore(release): vX.Y.Z`.
4. Try it without publishing. The packages stay with the run, where you can download them:

   ```sh
   git push origin develop develop:release/X.Y.Z
   ```

5. When that and CI have passed, move `main` to the same commit, push it, and tag it:

   ```sh
   git tag -a vX.Y.Z -m vX.Y.Z
   git push origin vX.Y.Z
   ```

6. Delete the branch `release/X.Y.Z`.

A version with a `-`, such as `0.2.0-rc.1`, becomes a pre-release. `install.sh` leaves it out
unless it is asked for with `--version`.

## What the workflow does

[`release.yml`](../.github/workflows/release.yml) has four jobs:

1. **check**: `Cargo.toml`, the changelog and the tag agree. For a tag, CI must have passed on
   its commit.
2. **linux**, on both processors: builds the binary and the packages, then installs each in a
   container of Rocky Linux 9, Fedora, openSUSE and Debian 12. There an ordinary user opens a
   file, compares two and pipes one in, with the package, the AppImage and `install.sh`.
3. **macos**: runs the tests, which CI doesn't do on macOS, then builds one binary for both
   processors, and installs and uses it.
4. **publish**, for a tag only: creates the GitHub release.

If it fails, there is a tag without a release. Run it again if the cause was GitHub's. If it
was ours, fix it and release the next version.

## Trying the packages here

On macOS, after `rustup target add aarch64-apple-darwin x86_64-apple-darwin`:

```sh
cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin
packaging/macos/package.sh X.Y.Z dist
packaging/verify/macos.sh X.Y.Z dist
```

On Linux, with `musl-tools`, `squashfs-tools`, Docker and `cargo-generate-rpm`:

```sh
cargo build --release --locked --target x86_64-unknown-linux-musl
packaging/linux/package.sh X.Y.Z x86_64-unknown-linux-musl dist
packaging/verify/linux-packages.sh dist
```

## Not done yet

- **Signing.** The macOS binary is not notarized, so macOS stops a copy that was downloaded
  with a browser. `install.sh` avoids that. The `.rpm` and `.deb` are not signed either.
- **Homebrew, COPR and crates.io.** Nothing is published there.
