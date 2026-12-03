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
`json`, and `detail` show safe text or pretty JSON; Markdown is readable source,
not full rich Markdown, and JSON is not yet a collapsible tree.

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

Server-side filters are ordinary tool arguments. Search currently filters the
navigation list; result queries use forms. Refresh is another explicit invocation.
Automatic refresh, cursor/offset pagination strategies, configurable built-in
keymaps, response unions and JMESPath are deferred. Unknown keys for these features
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
