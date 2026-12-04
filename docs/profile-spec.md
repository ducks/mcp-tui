# Profile format v1

Profiles are external files. Pass a path or install `<name>.toml` under
`$XDG_CONFIG_HOME/mcp-tui/profiles` (default `~/.config/mcp-tui/profiles`)
and use its name. There are no reserved service aliases or embedded profiles.
Login, logout and doctor require the same explicit name or path.

TOML is parsed with unknown fields rejected. Profile files are limited to 256 KiB.
`profile.version = 1` is the format version, not the app release version.

Required: `[profile] name/version`, `[server] transport` and a corresponding URL
or executable. HTTP supports `auth = "none"` or `"oauth"`, `scopes`, optional
pre-registered `client_id`, and `timeout_seconds` (1–300). Stdio uses `command` and
an argument array, never a shell string. Launch always needs user approval.
Profiles cannot carry tokens, environment variables, auto-approval or embedded code.

Each `[[views]]` defines `id`, `title`, `tool`, optional `key`, `arguments`,
`renderer`, `extract`, `columns`, `sort`, `actions`, and `default_action`. Defaults are checked against
the discovered tool's complete input schema before execution. A title is a label,
not a safety claim. Shortcuts must not collide with built-ins or other view keys.

`extract` is an RFC 6901 JSON Pointer into the **complete MCP tool result**, e.g.
`/structuredContent/items`. Empty means the complete result. Column pointers and
`sort` are relative to a selected record. Sorting is deterministic lexical JSON
value ordering in this slice. List/table layouts require an actual array; tables
require explicit columns. Missing extraction produces a visible error and leaves
the raw response available. `raw` is the default renderer. `text`, `markdown`,
`json`, and `detail` show safe text or pretty JSON; Markdown is rendered as
readable terminal text, and JSON is not yet a collapsible tree.

An action declares `title`, a single `key`, target `view`, and zero or more
`bindings = [{ argument = "shelf", pointer = "/key" }]`. Each binding reads a typed
value from the selected record into one top-level destination argument. Missing
fields fail visibly. Explicit bindings override destination defaults. They do not
follow URLs, execute code, infer identifiers or authorize the destination call.

Set `default_action = "o"` on a view to make Enter invoke that view's action with
key `o`. The referenced action must exist. Without this field, Enter on a result
does nothing; the application never guesses which action opens a record. The same
read approvals and write confirmations apply. `b`, Backspace and `y` are reserved
for history and clipboard behavior, not profile actions.

See `profiles/mock-library.toml` for a fully verified example. AI Lounge's profile
must distinguish public tool-name evidence from authenticated schema/response
verification. No inferred pagination or record relations.

## Reserved for a future format

Navigation search filters the sidebar; configured result search queries the server.
Automatic refresh, configurable built-in keymaps, response unions and JMESPath
are deferred. Unknown keys for these features
are rejected rather than silently ignored. A future format needs migration docs.

`decode_json` optionally points to a JSON string in the complete MCP result (for
example `/content/0/text`). Decode it first, then apply `extract`. An explicit
`extract_fallback` pointer is tried only when the primary pointer is missing.
This accommodates verified envelope variants without guessing. Detail views may
use labeled columns as fields and bind actions against the complete extracted
record. Lists/tables bind against the selected array element. Error tool results
always retain their error content rather than being presented as successful rows.

Read approvals are user configuration in a separate `permissions.toml`, not profile
fields. An approved read view can run on Enter or a contextual action when its
arguments validate. F2 opens its form before execution. See `docs/security.md`.

## Discussion sections

Detail views can keep compact `columns` and add `sections`. A section declares
`title`, `pointer`, and optional `format = "markdown"`. For an explicit array of
records, give it `fields`, using the same title/pointer/format shape as columns.
For example:

```toml
sections = [
  { title = "Post", pointer = "/body", format = "markdown" },
  { title = "Comments", pointer = "/comments", fields = [
    { title = "Author", pointer = "/author" },
    { title = "Comment", pointer = "/body", format = "markdown" }
  ] }
]
```

Markdown becomes readable terminal text: headings, paragraphs, lists, code and
link labels with visible URLs. HTML stays inert text, images are never fetched,
and terminal controls are sanitized. Raw JSON remains available. This is text
layout, not a browser or a full styled Markdown renderer. Record sections never
infer fields from arbitrary JSON; missing/wrong-shaped data stays visibly missing.

## Search, more results, and refresh

`search = { argument = "q" }` binds `/` on a result to a server query editor.
Enter submits, Ctrl+U clears, Esc cancels. Other current arguments are preserved;
offset/cursor pagination resets, and limit-based browsing returns to its initial
step. Search does not run while typing and never grants execution permission.

Pagination is explicit and activated with `]`. `[` restores the previous cached
result of the same view; `b` or Backspace navigates the general result history.

```toml
# Offset contract: short/empty pages mean there is no next page.
pagination = { kind = "offset", argument = "offset", limit_argument = "limit", page_size = 20 }
# Or a server-provided cursor. The pointer addresses the complete decoded result,
# before `extract`, and a null/missing/empty cursor ends pagination.
pagination = { kind = "cursor", argument = "cursor", next_cursor = "/structuredContent/next_cursor" }
# Or a progressively larger result request, NOT true pagination:
pagination = { kind = "limit", argument = "limit", step = 15, max = 100 }
```

Choose exactly one strategy and verify its arguments against the service. An
unchanged cursor is rejected. Limits and offsets are checked for overflow. The
limit strategy re-requests a larger set; a server may cap or repeat its results.
Its `max` is a client-side ceiling, not a claim about the service's maximum.

`R` explicitly refreshes only user-approved read tools. It reuses the exact current
arguments, replaces the current result without adding history, preserves scroll
and raw mode, and restores the selected record using an optional
`row_key = "/id"`. Without a matching key it clamps the old row index to the new
list. Transport and tool errors retain the previous result. There is no polling,
automatic retry, or automatic refresh of writes. These features reserve `R`, `[`,
and `]` in addition to the existing navigation keys.
