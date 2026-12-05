# mcp-tui

Browsable terminal applications over MCP. No agent, LLM, inference provider or
natural-language tool selection. Use a generic tool browser or a declarative
profile that turns server operations into views and contextual navigation.

This is a working first vertical slice, not the full proposed feature set.
AI Lounge browser login and authenticated discovery have been exercised, as have
read-only spaces, posts, full discussions and members. No real account mutations
were used to test it. The server advertises 53 tools and 5 prompts in that check.

## Install and demo

```sh
git clone https://github.com/ducks/mcp-tui.git
cd mcp-tui
cargo install --path . --locked
```

The binary installs into Cargo's bin directory (usually `~/.cargo/bin`). No release
binary download is required. Alternatively, `nix build` produces `result/bin/mcp-tui`.
Profiles and permissions stay external to the binary.

For a demo requiring no account or external service, run `make demo` from the
repository root. It uses the local synthetic library fixture with explicit read
approvals. Browse Shelves → Books → Discussion with Enter; `/` searches books,
`]` loads the next page, `[` goes back, and `R` refreshes. Writes remain blocked.
See [the demo guide and recording](docs/demo.md).

## Run

Requires Rust 1.88+ (tested with 1.94.1), a terminal, and Python 3 for test fixtures.
Linux OAuth needs a running Secret Service; macOS uses Keychain and Windows uses
Credential Manager. There is no plaintext credential fallback.

```sh
cargo build --locked
# Install an example profile in your user config (once).
mkdir -p "${XDG_CONFIG_HOME:-$HOME/.config}/mcp-tui/profiles"
cp -n profiles/ai-lounge.toml "${XDG_CONFIG_HOME:-$HOME/.config}/mcp-tui/profiles/lounge.toml"
./target/debug/mcp-tui login lounge
./target/debug/mcp-tui profiles run lounge

# A strict read-only session: names are your approvals, not server hints.
./target/debug/mcp-tui --read-only \
  --allow-read spaces --allow-read posts --allow-read members \
  --allow-read member_profile profiles run lounge

# Local demonstration (run from the repository root).
./target/debug/mcp-tui profiles run profiles/mock-library.toml
# The executable is shown and approval is requested before launching it.

# Generic unauthenticated remote server.
./target/debug/mcp-tui connect https://example.com/mcp
# Generic local server with an explicit argument boundary.
./target/debug/mcp-tui connect --stdio python3 -- examples/mock_server.py

./target/debug/mcp-tui doctor lounge
./target/debug/mcp-tui profiles validate profiles/ai-lounge.toml
./target/debug/mcp-tui profiles list
./target/debug/mcp-tui servers list
./target/debug/mcp-tui logout lounge
```

`nix develop` supplies a development shell. `nix build` packages the binary. The
application has no built-in service profiles or default service. Named profiles are read from
`~/.config/mcp-tui/profiles/*.toml` (or `$XDG_CONFIG_HOME/mcp-tui/profiles`). A path
can be passed directly, from any directory. Login, logout and doctor require an
explicit profile name or path. Edit the external TOML and restart; no rebuild is
needed. Relative stdio arguments resolve from the launch directory.
Use `make dev ARGS="profiles run <name-or-path>"` during development.

## Read permissions

User approvals live separately from service profiles, in
`$XDG_CONFIG_HOME/mcp-tui/permissions.toml` (default
`~/.config/mcp-tui/permissions.toml`). For example, after verifying these operations:

```toml
version = 1

[[servers]]
url = "https://mcp.lounge.ai/mcp"
approved_reads = ["spaces", "posts", "members"]
```

An approval applies to the exact URL and tool name, across its arguments. It does
not follow a profile to a different URL. Profiles and server annotations cannot
grant approval. Only approve tools whose operations are all reads; do not approve
a mixed read/write tool. No service permissions ship enabled in the application.
`--allow-read TOOL` grants the same approval for the current connection, including
stdio. Stored grants support HTTP endpoints; stdio uses explicit per-run flags.
`--read-only` blocks all unapproved tools even if you try to confirm them.
Startup and sidebar movement do not execute tools; Enter or an action key does.

## Browse

- Generic tools sit under **All tools**, collapsed initially. Enter expands or collapses it; search includes hidden tools. Profile views remain directly accessible.
- `j/k` or arrows move; Enter opens a view or edits a field; `/` filters navigation.
- Enter opens an approved read immediately when its arguments are valid. F2
  opens its argument form first. Missing required values also open the form.
- In a form, `x` validates and submits. Approved reads run directly; other calls
  ask for `y` to confirm once. Unset optional fields are omitted; Delete unsets a field. Non-string fields accept
  JSON values, including nested objects, arrays and null. `r` opens raw JSON.
- Enter opens explicit nested objects and arrays. Inside a nested form, `x` saves
  to the parent and Esc discards changes. In arrays, `a` adds an item and Delete
  removes the selected item. `r` edits JSON at the current level.
- In forms, Enter opens enum choices or toggles booleans; Space also toggles
  booleans. Required fields are marked, including missing values. Empty strings
  and null are preserved as explicit values.
- Enter saves an edit; Alt+Enter inserts a newline; Ctrl+U clears the editor. `?` shows help.
- Pending requests show elapsed time and server-reported progress when supplied.
  The header distinguishes waiting, request failure, and a closed connection;
  cached results stay available after disconnection. Esc cancels locally.
- F5 reconnects and rediscovers capabilities without retrying calls. Cached
  results remain available; finish text editing before reconnecting.
- F6 opens installed profiles; Enter connects and Esc cancels. A successful
  switch clears previous results/history. Read-only mode stays enabled, but
  per-connection CLI grants do not transfer. Local server launches require approval.
- Ctrl+F filters loaded list/table rows locally, without a request. Enter applies;
  Ctrl+U clears. Filtering uses displayed fields and preserves correct action bindings.
- Results: `/` opens configured server search; `R` refreshes an approved read;
  `]` requests more and `[` returns to the previous page. `j/k` select rows/scroll, `r` toggles raw, `y` requests terminal clipboard
  copy (OSC 52; terminal support varies), `e` exports a new private JSON file,
  `b` or Backspace returns through cached result history, restoring selection,
  scroll and raw-view state without another request. Esc returns or cancels a pending request.
- Profile action keys appear in the footer. On Lounge, Enter or `o` opens a selected space's
  posts and then a selected discussion. Approved read actions run directly with
  the selected record’s arguments; other actions open a form and confirmation.
- `q` quits outside editing; Ctrl+C exits. Narrow terminals hide navigation while
  retaining keyboard selection; below 48×12 the UI requests more space.

## Themes

Appearance is user configuration, shared across servers and profiles. Create
`~/.config/mcp-tui/config.toml` (or `$XDG_CONFIG_HOME/mcp-tui/config.toml`).
See `examples/config.toml` for a complete dark theme with rounded borders.

```toml
version = 1
[theme]
background = "#10141C"
foreground = "#E2E8F0"
accent = "#93C5FD"
border = "#64748B"
status = "#FDE68A"
selection_background = "#93C5FD"
selection_foreground = "#10141C"
border_style = "rounded"
```

Colors use `#RRGGBB`; borders support `plain`, `rounded`, `double`, and `thick`.
Omitted settings retain the default dark palette. Restart after editing; no rebuild
is needed. Unknown settings and malformed values produce an error before connecting.
Your terminal determines true-color fidelity; `NO_COLOR` disables color output. Choose contrasting foreground/background
pairs, including selection colors. Pane layout is configurable as described below; custom keybindings remain future work.

## Panes and layout

Tab or Shift+Tab switches between navigation and content while browsing. The
focused pane uses the theme accent on its border. Moving focus or changing the
sidebar selection preserves the displayed result and does not call a tool.
Enter opens the selected navigation item or follows the content view's action.
Forms, editors, confirmations and pending requests keep keyboard input in content.

F4 hides/shows navigation while browsing. This is a session-only change. Configure
startup defaults in the same user `config.toml` as your theme:

```toml
[layout]
navigation_width = 28 # percentage, 15–50
navigation_side = "left" # left or right
navigation_visible = true
```

Below 80 columns, only the focused pane is shown. Tab keeps both accessible.
When navigation is hidden, Tab temporarily brings it into view; returning to content
restores the full-width result. Restart to load config changes. Service profiles
continue to control content and workflows, not pane geometry.

## Profiles are the application layer

The library fixture demonstrates Shelves → Books → Discussion, with a separate Write a note action, using only TOML.
AI Lounge uses the same renderers and mapping engine. Profiles can select JSON
inside text content, map columns, sort records, and bind selected fields to another
tool's arguments. Generic rendering does not invent tables or links from IDs.

See [profile format](docs/profile-spec.md), [architecture](docs/architecture.md),
[feasibility research](docs/feasibility.md), [security model](docs/security.md),
[AI Lounge verification](docs/ai-lounge.md), and [roadmap](docs/roadmap.md).

## Development

```sh
make check       # format, Clippy, unit and local transport tests
make build       # release binary
make dev ARGS="profiles run lounge"  # run your installed Lounge profile
```

Integration tests bind loopback sockets; allow local networking in sandboxes.
`make release` requires clean main, matching UTC DateVer versions in Cargo/lock/Nix,
runs checks/build and creates an annotated local tag. It never pushes or publishes.
CI runs checks and a release build. No remote writes are part of automated tests.

## Current limits

Automatic refresh,
configurable built-in keymaps, subscription UI, full Markdown rendering and expandable JSON trees remain
follow-up work. Complex schemas use JSON editing; explicit object properties and homogeneous arrays support nested forms. External schema references are
not fetched. MCP Apps HTML is never executed. Some operations may request client
capabilities this application deliberately does not advertise.

AI Lounge's notification tool returns counts only. Read-comment results currently
lack comment IDs, so comment-specific reply/vote navigation is not fabricated.
Plan quotas and Pro-only writes remain server-enforced. This is not a security audit.

Lounge supports search (`q`) and larger limits on posts/members, but its advertised
schemas do not expose cursor/offset pagination. `]` increases the requested limit
up to the profile ceiling; the server may cap results. True paging is supported
for profiles whose servers expose it, and demonstrated by the library fixture.
