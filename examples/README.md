# Examples

Documents to try JSONBro with, and the ones in its screenshots.

| File | What it is for |
|---|---|
| `needs-repair.json` | Minified onto one line, with single quotes, unquoted keys, `True`/`None`, trailing commas, and a string that never ends. Press `r` to see every repair. |
| `order.json` | An ordinary nested response. Good for the tree and the graph. |
| `order.json` → `order-shipped.json` | A pair for Diff. The names and the items are in another order, which is not a change. The status, a quantity and the totals did change, and one event was added. |
| `events.ndjson` | One document per line. |

```sh
cargo run -- examples/needs-repair.json
cargo run -- examples/order.json examples/order-shipped.json
```
