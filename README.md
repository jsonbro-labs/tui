# JSONBro for the terminal

Read, picture and compare JSON in the terminal, even when it is broken. JSONBro repairs it,
shows you what it repaired, and leaves your files alone unless you save over them.

```sh
jsonbro response.json            # format, search, repair
jsonbro before.json after.json   # compare
curl -s https://example.com/api | jsonbro
jsonbro                          # start empty and paste something
```

Built with [Ratatui](https://ratatui.rs) on
[`jsonbro-core`](https://github.com/jsonbro-labs/core), the engine every JSONBro frontend
is moving to. Colors are your terminal's own.

## Views

Press `1`, `2` or `3`, or click them.

- **Format** shows the repaired and indented text. `r` lists the repairs, and moving through
  them moves the text too. `s` puts the source next to it.
- **Visual** shows a tree. `t` turns it into a graph, with a card for each object and array.
  The selected node, folds and search carry over between the two.
- **Diff** lists the differences between two documents. Apply or reject each one, then save
  the original with the applied changes in it. `S` turns on strict mode, which leaves out
  what is only in the modified document.

## Keys

The bottom line shows the ones that matter where you are, and `?` shows all of them.

| Anywhere | |
|---|---|
| `o` `p` `e` | Open a file, paste, edit in `$VISUAL` or `$EDITOR` |
| `w` `y` | Save, copy a path, a value or everything |
| `d` | Compare this document with another |
| `H` | History |
| `Ctrl+K` `q` | Clear, quit |

| In a document | |
|---|---|
| `↑` `↓` or `j` `k` | Move. Also `PgUp` `PgDn` `Ctrl+U` `Ctrl+D` `g` `G` |
| `←` `→` or `h` `l` | Close and step out, open and step in |
| `Space` or `Enter` | Fold or unfold |
| `C` `E` `-` `+` | Fold all, unfold all, one level less, one level more |
| `Shift+←` `Shift+→` or `<` `>` | Scroll sideways, `0` to go back |
| `/` then `n` `N` | Search, next, previous |
| `#` | Line numbers |

| In the list of changes | |
|---|---|
| `a` `x` `u` | Apply, reject, undo |
| `A` `X` `U` | The same for all that are listed |
| `f` | List all, added, removed or modified ones |
| `Tab` | Go to the documents and back |

While typing a search, `Tab` switches between everywhere, keys and values, `Ctrl+T` tells
uppercase from lowercase, and `Ctrl+R` takes the term for a regular expression.

The mouse selects, folds, scrolls and drags the graph. To select text with it, hold the key
your terminal has for that, often `Shift` or `Option`, or start with `--no-mouse`.

## One document per line

`.ndjson` and `.jsonl` files hold one document per line. All of them are shown together as
an array, so the path of the first one is `$[0]`. Each line is repaired on its own, and
repairs name the line of the file. Saving to a file with one of these endings writes lines
again. Use `--lines` to read piped input or any other file this way.

## What it keeps

Files you open, and the text of documents and comparisons, are kept in
`~/.local/state/jsonbro/history.json`, or under `$XDG_STATE_HOME`. Only you can read that
file. It holds 20 files, 50 documents and 50 comparisons, and the first 128 KB of each text.
Use `--no-history` to neither read nor write it.

Over SSH, copying goes through your terminal, which has to support OSC 52.

## Development

Rust 1.93 or newer.

```sh
cargo run -- ../JSONBro/examples/needs-repair.json
cargo test
cargo clippy --all-targets -- -D warnings
```

| File | Holds |
|---|---|
| `src/main.rs` | Arguments |
| `src/terminal.rs` | The event loop, clipboard and editor |
| `src/app.rs` | State, and what each key does to it |
| `src/ui.rs`, `src/theme.rs` | Drawing, colors |
| `src/dialogs.rs` | Opening, saving, history |
| `src/document.rs` | Reading, and finding the line for every repair |
| `src/outline.rs` | Moving, folding and searching in a document |
| `src/source.rs` | The source next to the text |
| `src/graph.rs` | The graph: layout, drawing, moving |
| `src/diff.rs` | Comparing and applying |
| `src/history.rs`, `src/files.rs` | What is kept, and writing files safely |

`jsonbro-core` is pinned to a commit in `Cargo.toml`. To try a local checkout without
editing that file:

```sh
cargo run --config 'patch."https://github.com/jsonbro-labs/core".jsonbro-core.path="../core/crates/jsonbro-core"' -- file.json
```

This rewrites `Cargo.lock`, so restore it before you commit.
