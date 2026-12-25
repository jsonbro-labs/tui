<!-- Its source is images/banner.svg. images/build.py makes every picture on this page. -->
<p align="center">
  <img src="images/banner.png" alt="JSONBro for the terminal. Format it. Picture it. Compare it. A broken line of JSON, repaired and drawn as a card." width="100%">
</p>

<h1 align="center">JSONBro for the terminal</h1>

<p align="center">
  <strong>Format it. Picture it. Compare it.</strong><br>
  A workbench for JSON, inside your terminal.
</p>

<p align="center">
  <a href="https://github.com/jsonbro-labs/tui/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/jsonbro-labs/tui/ci.yml?style=for-the-badge&amp;logo=githubactions&amp;logoColor=white&amp;label=Tests&amp;labelColor=0A192F" alt="Test status"></a>
  <a href="https://github.com/jsonbro-labs/tui/releases/latest"><img src="https://img.shields.io/github/v/release/jsonbro-labs/tui?style=for-the-badge&amp;label=Release&amp;labelColor=0A192F&amp;color=1667F2" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Runs%20on-macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-1667F2?style=for-the-badge&amp;labelColor=0A192F" alt="Runs on macOS, Linux and Windows">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-1667F2?style=for-the-badge&amp;labelColor=0A192F" alt="MIT license"></a>
</p>

<p align="center">
  <a href="#getting-started"><strong>Install it →</strong></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/jsonbro-labs/vscode"><strong>Get it for VS Code →</strong></a>
</p>

---

## Why JSONBro

You `curl` an API and get one line, 400 KB long, with one wrong quote in it. Your tools tell you it's invalid and stop there.

JSONBro **repairs it, shows you what it repaired, and gets out of the way.**

- **It fixes JSON, it doesn't grade it.** Single quotes, trailing commas, `True`/`None`, unquoted keys, a string that never ends. What it repaired is listed, down to the line and column, and picking a repair takes you there. A few small ones, such as dropped trailing commas, are not in the list, and <kbd>r</kbd> names the first of those instead.
- **It doesn't fall over on big files.** A 12 MB document, 1.1 million lines once formatted, opens in 0.2 seconds on an M4 Mac.
- **It doesn't touch your numbers.** `9007199254740993123` and `1e400` keep their digits instead of being rounded.
- **It leaves your files alone.** None of them changes unless you save over it.

---

## Three ways to look at a document

Press <kbd>1</kbd>, <kbd>2</kbd> or <kbd>3</kbd>, or click them.

### Format

<p align="center">
  <img src="images/format.png" alt="A broken document beside its formatted text, with the list of repairs below" width="100%">
</p>

The repaired text, with folding, line numbers, and a search that can look in **keys only**, **values only**, or both. <kbd>r</kbd> lists what was repaired, and moving through the list moves the text too. <kbd>s</kbd> puts the source next to it.

### Visual

The same document drawn instead of written, as an indented **tree** or as a **graph** of cards. Fold and unfold in either, walk it with the arrow keys, and copy any node's path, value or whole subtree. <kbd>t</kbd> switches between the two, and what you selected, folded and searched for stays.

<p align="center">
  <img src="images/visual.png" alt="A document drawn as a tree, beside its formatted text" width="100%">
  <br><sub><em>Tree, beside the text it stands for</em></sub>
</p>

<p align="center">
  <img src="images/graph.png" alt="The same document drawn as a graph of cards and links" width="100%">
  <br><sub><em>The same document as a graph, with one pane taking all the room</em></sub>
</p>

### Diff

<p align="center">
  <img src="images/diff.png" alt="Comparing two documents, with every change listed by path" width="100%">
</p>

A real structural comparison, not a line diff: reordered keys are not changes, and array elements are matched by content rather than by position. Select a change to see where it is **in both documents**. Apply the ones you want to the original, then save the result.

---

## It remembers

<p align="center">
  <img src="images/history.png" alt="The history, with recent files, documents and comparisons" width="100%">
</p>

- **<kbd>H</kbd> opens the history**: recent files, documents and comparisons. Pin what you want to keep, rename it, or mark several and remove them together.
- **History has a budget.** The same document is kept once, and there is a limit on everything it holds.
- **It's yours.** Only you can read the file it is in, and `--no-history` neither reads nor writes it.

---

## Getting started

On macOS or Linux, without `sudo`, into `~/.local/bin`:

```sh
curl -fsSL https://raw.githubusercontent.com/jsonbro-labs/tui/main/install.sh | sh
```

Or take a file from the [latest release](https://github.com/jsonbro-labs/tui/releases/latest):

| System | File |
|---|---|
| Debian, Ubuntu and others with `apt` | `jsonbro_*.deb` |
| Fedora, RHEL and others with `dnf` | `jsonbro-*.rpm` |
| Any Linux | `jsonbro-*.AppImage`, or `jsonbro-*-linux-*.tar.gz` |
| macOS 11 or newer | `jsonbro-*-macos-universal.tar.gz` |

They are for Intel (`x86_64`, `amd64`) and ARM (`aarch64`, `arm64`), and the macOS one is for both. There is no download for Windows yet.

<details>
<summary><strong>Build it, update it, remove it</strong></summary>

<br>

With [Rust](https://rustup.rs) 1.93 or newer, on macOS, Linux or Windows:

```sh
cargo install --locked --git https://github.com/jsonbro-labs/tui
```

| Installed with | Update | Remove |
|---|---|---|
| The command at the top | Run it again | Run it with `sh -s -- --uninstall` at the end |
| `.deb` | Install the new one | `sudo apt remove jsonbro` |
| `.rpm` | Install the new one | `sudo dnf remove jsonbro` |
| Cargo | Run it again | `cargo uninstall jsonbro-tui` |

None of these removes your settings and history. macOS stops a copy you downloaded with a browser, because it is not notarized. `xattr -d com.apple.quarantine jsonbro` allows it.

</details>

Then give it something to read:

```sh
jsonbro response.json            # format, search, repair
jsonbro before.json after.json   # compare
curl -s https://example.com/api | jsonbro
jsonbro                          # start empty and paste something
```

The documents in these pictures are in [`examples`](examples).

### Keyboard

The bottom line shows the keys that matter where you are, and <kbd>?</kbd> shows all of them.

| | |
|---|---|
| <kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> | Format, Visual, Diff |
| <kbd>o</kbd> <kbd>p</kbd> <kbd>e</kbd> | Open a file, paste, edit in your `$EDITOR` |
| <kbd>w</kbd> <kbd>y</kbd> | Save, copy |
| <kbd>/</kbd> then <kbd>n</kbd> <kbd>N</kbd> | Search, next, previous |
| <kbd>Space</kbd> | Fold or unfold |
| <kbd>d</kbd> | Compare this document with another |
| <kbd>z</kbd> | Give one pane all the room, and back |
| <kbd>H</kbd> <kbd>q</kbd> | History, quit |

<details>
<summary><strong>All keys</strong></summary>

<br>

| Anywhere | |
|---|---|
| <kbd>o</kbd> <kbd>p</kbd> <kbd>e</kbd> | Open a file, paste, edit in `$VISUAL` or `$EDITOR` |
| <kbd>w</kbd> <kbd>y</kbd> | Save, copy a path, a value or everything |
| <kbd>d</kbd> | Compare this document with another |
| <kbd>H</kbd> | History |
| <kbd>z</kbd> | Give one pane all the room, and back |
| <kbd>[</kbd> <kbd>]</kbd> | Move the border between panes |
| <kbd>Ctrl</kbd>+<kbd>K</kbd> | Clear. In Diff, the document you are in, or both from the list |
| <kbd>?</kbd> <kbd>q</kbd> | All keys, quit |

| In a document | |
|---|---|
| <kbd>↑</kbd> <kbd>↓</kbd> or <kbd>j</kbd> <kbd>k</kbd> | Move. Also <kbd>PgUp</kbd> <kbd>PgDn</kbd> <kbd>Ctrl</kbd>+<kbd>U</kbd> <kbd>Ctrl</kbd>+<kbd>D</kbd> <kbd>g</kbd> <kbd>G</kbd> |
| <kbd>←</kbd> <kbd>→</kbd> or <kbd>h</kbd> <kbd>l</kbd> | Close and step out, open and step in |
| <kbd>Space</kbd> or <kbd>Enter</kbd> | Fold or unfold |
| <kbd>C</kbd> <kbd>E</kbd> <kbd>-</kbd> <kbd>+</kbd> | Fold all, unfold all, one level less, one level more |
| <kbd><</kbd> <kbd>></kbd> or <kbd>Shift</kbd>+<kbd>←</kbd> <kbd>→</kbd> | Scroll sideways, <kbd>0</kbd> to go back |
| <kbd>#</kbd> | Line numbers |
| <kbd>r</kbd> <kbd>s</kbd> | In Format, the repairs and the source |
| <kbd>t</kbd> <kbd>s</kbd> | In Visual, tree or graph, and the text beside it |

| While typing a search | |
|---|---|
| <kbd>Tab</kbd> | Everywhere, keys only, values only |
| <kbd>Ctrl</kbd>+<kbd>T</kbd> | Tell uppercase from lowercase |
| <kbd>Ctrl</kbd>+<kbd>R</kbd> | Regular expression |

| In the list of changes | |
|---|---|
| <kbd>a</kbd> <kbd>x</kbd> <kbd>u</kbd> | Apply, reject, undo |
| <kbd>A</kbd> <kbd>X</kbd> <kbd>U</kbd> | The same for all that are listed |
| <kbd>f</kbd> | List all, added, removed or modified ones |
| <kbd>S</kbd> | Strict mode: leave out what is only in the modified document |
| <kbd>Tab</kbd> | Go to the documents and back |

</details>

The mouse selects, folds, scrolls and drags the graph. To select text with it, hold the key your terminal has for that, often <kbd>Shift</kbd> or <kbd>Option</kbd>, or start with `--no-mouse`.

---

## Settings

Sensible out of the box. Everything below is optional, and goes in `~/.config/jsonbro/config.yaml`. This writes a file that lists every setting, and never replaces yours:

```sh
jsonbro --init-config
```

<details>
<summary><strong>All settings</strong></summary>

<br>

| Setting | Default | What it does |
|---|---|---|
| `indent` | `2` | Spaces for each level, up to 16. |
| `strict` | `false` | Leave out of comparisons what is only in the second document. |
| `history` | `true` | Remember files and documents. |
| `mouse` | `true` | Use the mouse. |
| `line_numbers` | `true` | Show line numbers. |
| `show_source` | `false` | Show the source next to the formatted text. |
| `visual` | `tree` | Start Visual with a `tree` or a `graph`. |
| `split` | `50` | Percent of the room for the source, or the text beside a picture, 20 to 80. |
| `search` | `all` | Search in `all`, `keys` or `values` at first. |
| `array_align_budget` | `1000000` | How much work to put into matching up the items of two arrays. |
| `history_entries` | `50` | Documents to remember, and as many comparisons. |
| `history_entry_kb` | `128` | How much of each text to keep. |
| `history_total_mb` | `5` | How much to keep in all. |
| `icons` | `unicode` | `unicode`, `nerd` or `none`. |
| `theme` | `terminal` | `terminal`, `catppuccin-mocha`, `dracula`, `gruvbox-dark` or `github-light`. |
| `colors` | | Colors to use instead of the theme's. |

Options on the command line go before the file. `--config FILE` reads another one, and `--no-config` none. A mistake in the file is reported with its line, and nothing is opened.

The file is under `$XDG_CONFIG_HOME` if you set that, and in `%APPDATA%\jsonbro\config.yaml` on Windows.

</details>

### Themes and icons

<p align="center">
  <img src="images/themes.png" alt="The same document in the themes catppuccin-mocha, gruvbox-dark, dracula and github-light" width="100%">
</p>

Without a setting, JSONBro uses your terminal's own colors, and icons that most fonts have. The pictures on this page use:

```yaml
theme: catppuccin-mocha
icons: nerd             # needs a Nerd Font in your terminal
```

If you see boxes or question marks with `nerd`, your terminal is not using a [Nerd Font](https://www.nerdfonts.com). `none` leaves out all icons but the ones that tell you something, such as `+` and `−`.

<details>
<summary><strong>Changing single colors</strong></summary>

<br>

```yaml
theme: gruvbox-dark
colors:
  background: default   # keep the terminal's
  key: light-blue       # a color of the terminal
  number: 208           # one of its 256 colors
  accent: "#ff8800"     # quotes are needed, or YAML takes it for a comment
```

[`src/config.yaml`](src/config.yaml) lists all colors. Terminals that do not announce 24-bit color in `$COLORTERM` get the closest of the 256 colors. If `$NO_COLOR` is set there are none at all, whatever the theme.

</details>

### The engine

Reading, repairing, formatting, searching and comparing all happen in the [JSONBro core](https://github.com/jsonbro-labs/core), written in Rust. The [VS Code extension](https://github.com/jsonbro-labs/vscode) uses the same one. The interface is built with [Ratatui](https://ratatui.rs).

---

## Good to know

- **Nothing leaves your machine.** There is no network code in it.
- **One document per line works too.** `.ndjson` and `.jsonl` files are shown together as an array, so the first one is `$[0]`. Each line is repaired on its own, and saving to such a file writes lines again. Use `--lines` for piped input or any other file.
- **What it keeps** is in `~/.local/state/jsonbro/history.json`, or under `$XDG_STATE_HOME`: 20 files, 50 documents and 50 comparisons, and the first 128 KB of each text, unless you set other limits.
- **Over SSH**, copying goes through your terminal, which has to support OSC 52.
- Found a bug or want something? [Open an issue](https://github.com/jsonbro-labs/tui/issues), with a sample if you can, and without any private data.

---

## Working on it

```sh
cargo run -- examples/needs-repair.json
cargo test
cargo clippy --all-targets -- -D warnings
```

How a version is released is in [docs/RELEASING.md](docs/RELEASING.md). After a change to how it looks, `python3 images/build.py` takes the pictures on this page again. What it needs is at the top of [the script](images/build.py).

<details>
<summary><strong>Where things are</strong></summary>

<br>

| File | Holds |
|---|---|
| `src/main.rs` | Arguments |
| `src/config.rs`, `src/config.yaml` | Settings, and the file `--init-config` writes |
| `src/terminal.rs` | The event loop, clipboard and editor |
| `src/app.rs` | State, and what each key does to it |
| `src/ui.rs`, `src/theme.rs`, `src/icons.rs` | Drawing, themes, icons |
| `src/dialogs.rs` | Opening, saving, history |
| `src/document.rs` | Reading, and finding the line for every repair |
| `src/outline.rs` | Moving, folding and searching in a document |
| `src/source.rs` | The source next to the text |
| `src/graph.rs` | The graph: layout, drawing, moving |
| `src/diff.rs` | Comparing and applying |
| `src/history.rs`, `src/files.rs` | What is kept, and writing files safely |
| `install.sh`, `packaging` | Installing, and making and testing the packages |

</details>

<details>
<summary><strong>Trying a local copy of the core</strong></summary>

<br>

`Cargo.toml` names a release of `jsonbro-core`. To try a local checkout without editing that file:

```sh
cargo run --config 'patch."https://github.com/jsonbro-labs/core".jsonbro-core.path="../core/crates/jsonbro-core"' -- file.json
```

This rewrites `Cargo.lock`, so restore it before you commit.

</details>

<br>

<p align="center">
  <a href="https://github.com/jsonbro-labs/tui">Source</a> ·
  <a href="https://github.com/jsonbro-labs/core">Core</a> ·
  <a href="https://github.com/jsonbro-labs/tui/issues">Issues</a> ·
  <a href="LICENSE">MIT</a>
</p>
