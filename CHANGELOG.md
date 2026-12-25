# Changelog

<!-- One line per item: this text becomes the GitHub release, which shows every line break. -->
What changed in each release of JSONBro for the terminal. Versions follow
[semantic versioning](https://semver.org).

## [Unreleased]

## [0.1.0] - 2026-12-25

The first release: a workbench for JSON inside your terminal, on the same engine as JSONBro for VS Code.

### Added

- **Format:** repairs JSON as people write it and lists each repair with its line and column. With folding, line numbers, the source beside the text, and a search in keys, values or both.
- **Visual:** the same document as an indented tree or a graph of cards.
- **Diff:** compares two documents by structure, not line by line, and applies the changes you pick.
- **History** of recent files, documents and comparisons, which you can pin, rename, limit or turn off.
- One document per line, as in `.ndjson` and `.jsonl` files.
- Long numbers keep the digits they were written with.
- Settings in `~/.config/jsonbro/config.yaml`, with four color themes besides your terminal's own, and icons for Nerd Fonts.
- Packages for macOS and Linux, on Intel and ARM.

[Unreleased]: https://github.com/jsonbro-labs/tui/compare/v0.1.0...develop
[0.1.0]: https://github.com/jsonbro-labs/tui/releases/tag/v0.1.0
