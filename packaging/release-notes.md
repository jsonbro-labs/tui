## Install

On macOS or Linux, without `sudo`, into `~/.local/bin`:

```sh
curl -fsSL https://raw.githubusercontent.com/jsonbro-labs/tui/main/install.sh | sh -s -- --version @VERSION@
```

Or download a file:

| System | File | Install |
|---|---|---|
| Debian, Ubuntu and others with `apt` | `jsonbro_@VERSION@_<arch>.deb` | `sudo apt install ./jsonbro_*.deb` |
| Fedora, RHEL and others with `dnf` | `jsonbro-@VERSION@-1.<arch>.rpm` | `sudo dnf install ./jsonbro-*.rpm` |
| Any Linux | `jsonbro-@VERSION@-linux-<arch>.AppImage` | `chmod +x` it and run it |
| Any Linux, without FUSE | `jsonbro-@VERSION@-linux-<arch>.tar.gz` | unpack it and run `jsonbro` |
| macOS 11 or newer, Apple silicon and Intel | `jsonbro-@VERSION@-macos-universal.tar.gz` | unpack it and run `jsonbro` |

`<arch>` is `x86_64` or `aarch64`, which a `.deb` calls `amd64` and `arm64`. `SHA256SUMS` has the checksum of every file.

macOS stops a copy you downloaded with a browser, because it is not notarized. `xattr -d com.apple.quarantine jsonbro` allows it. The command at the top does not need this.
