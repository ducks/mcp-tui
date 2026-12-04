# Show mcp-tui

The [terminal recording](demo.cast) uses only synthetic library data and a local
stdio fixture. It shows navigation, paging, search, refresh and a discussion with
Markdown and comments. Play it with an asciicast-compatible player, for example
`asciinema play docs/demo.cast`. It is not a recording of an authenticated account.

## Run it yourself

From the repository root, `make demo` builds and opens the fixture. Rust and
Python 3 are required; no account, OAuth or inference provider is involved. The
fixture is a test/demo server, not a production server implementation.

1. Enter opens Shelves, then Enter opens Books.
2. `]` requests the next page; `[` returns to the cached previous page.
3. `/` opens search. Type `network`, then Enter.
4. `R` refreshes the current query without losing your selection.
5. Enter opens the selected discussion. Scroll with j/k; `r` shows raw data.
6. Backspace returns. F2 edits arguments. `q` quits.

The demo explicitly approves only `shelves`, `books` and `book`, and runs in
read-only mode. The fixture's note action is intentionally blocked.

## Record again

`make record-demo DEMO_OUTPUT=/tmp/my-mcp-tui-demo.cast` produces an asciicast v2
recording by driving the actual binary in a PTY. It refuses to overwrite an
existing file. Recording uses an isolated temporary configuration and fixed local
fixture arguments, so it does not read OAuth credentials or call a remote service.
The shared terminal harness reconstructs screen updates for assertions.

## Use Lounge

Install the example profile into your user config, sign in with `mcp-tui login
lounge`, and set user read permissions as documented in the README. Lounge uses
the same application code as the fixture. Its posts/members tools expose search
and a larger result limit, but no true cursor/offset pagination. The profile's
More action is therefore a larger-limit request, not a fabricated next-page API.
