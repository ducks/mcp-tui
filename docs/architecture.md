# Architecture

One package exposes a reusable `mcp_tui` library and a terminal binary. The client
module does not import Ratatui or Crossterm. No model provider or agent is involved.

```
CLI / terminal interaction
        ↓ explicit user intent
Application state (navigation, forms, history, selection)
        ↓ profile mappings + user policy + complete-schema validation
rmcp client (discovery, requests, cancellation, OAuth)
        ↓
stdio subprocess / Streamable HTTP
```

- `client`: capability-gated discovery, protocol operations, request timeout.
- `auth`: SDK OAuth state machine, OS credential store, browser/loopback lifecycle.
- `schema`: form fields and full JSON Schema validation with no remote retrieval.
- `profile`: strict versioned TOML, explicit JSON Pointer mappings and actions.
- `browse`: pure search/pagination argument transformations, without network access.
- `config`: external profile discovery and destination-scoped switch policy.
- `settings`: strict, versioned user appearance data with no terminal dependency.
- `theme` (binary): one adapter translating appearance data into Ratatui styles.
- `security`: user-owned permission policy, transport validation, terminal text.
- `render`: conservative content conversion, explicit profile extraction.
- `ui/state`: application modes, cached results, selection, form state and permissions.
- `ui/actions`: synchronous keyboard-driven state transitions.
- `ui/keybindings`: pane shortcut mapping, applied only outside editing modes.
- `ui/runtime`: terminal lifecycle, asynchronous connection/call handling and cancellation.
- `ui/panes`: independent navigation, content, header/footer and layout rendering.

Startup discovers capabilities but never calls tools. User navigation to an
approved read executes it when its default/bound arguments validate. F2 opens the
form first, and missing or invalid arguments always require editing. Submission
validates; unapproved tools require confirmation and are blocked in read-only mode.
Selected-record actions merge typed pointers into view defaults and follow that
same policy. Permissions come from a separate user-owned file keyed by exact HTTP
URL, or explicit per-connection CLI flags; profiles cannot grant them. Unknown/missing tools stay available through the
generic browser where possible; doctor reports unavailable profile tools.

The event loop remains responsive while a request is pending: Esc drops the future
and the SDK sends best-effort cancellation. A timeout has the same uncertainty for
remote side effects. No mutation retry is automatic. Results are session-local;
result history restores selection/scroll/raw state without refetching. A profile
can explicitly bind Enter to an action via `default_action`; absent that mapping,
Enter never guesses a relation. Exports do not overwrite existing paths. Exiting restores terminal
state and closes the client/child process.

MCP prompts are retrieved as messages, not executed. Server sampling is unsupported
and not advertised. HTML MCP Apps remain content/metadata, not executable UI.
Profile rendering never changes the protocol or adds a service-specific branch.

## Incremental boundaries

The terminal maintains one active connection. Configured profiles live in
`$XDG_CONFIG_HOME/mcp-tui/profiles` (or `~/.config/mcp-tui/profiles`). F6 lists
validated profiles and destinations; selecting one connects and discovers before
replacing the active connection. Failure or cancellation retains the old connection.
Successful switching clears old results/history and loads only the new destination's
persistent read grants, preserving read-only mode. Local process launches require
fresh approval. No tools execute during switching. Independent library callers may
create multiple connections through the UI-independent client.

F5 reconnects the current server only after successful handshake/discovery; cached
results remain and no call is replayed. Stale tool metadata is refreshed before
reopening cached results. Background refresh and subscription UI remain
follow-up work.

## Connection and request feedback

The client exposes transport closure and an optional per-call watch sender for
progress. The rmcp request handle supplies the actual protocol progress token;
only matching notifications reach that call's observer. A bounded broadcast queue
holds up to 32 notifications and each observer retains only its latest update.
Messages are truncated to 512 characters and terminal-sanitized before publication.
The TUI redraws elapsed feedback at 250 ms intervals, including during reconnect
and profile switching. It does not generate synthetic completion percentages.

Idle closure detection observes the SDK connection state, without network probes.
Ready means the local session is open, not that a remote HTTP service was recently
health-checked. HTTP failures may appear only on the next explicit request.
Request errors do not imply disconnection. Cached results survive closure.
Tool progress calls use SDK request handles and best-effort cancellation on drop
or timeout; they reject unsupported continuation responses. No calls are retried.
Resources and prompts show elapsed time without server progress in this slice.

## Structured argument forms

Explicit object properties and homogeneous array items open nested forms using
parent frames. Frames retain unknown object members, selection and original values;
Escape discards the child and saving writes only to its parent field. Missing
optional objects remain missing unless saved. Array deletion removes an element,
while an added unset element must receive a value before saving. Nested save does
not call tools. Root submission validates the complete schema and applies policy.

Unions, references, tuple arrays and schema compositions retain JSON editing.
Raw editing within a child saves to that child, never directly to the server.
Visual nesting is limited to 32 levels; raw JSON remains available beyond it.
Container values are summarized in forms so nested values are not dumped inline.

## Appearance boundary

User settings load from `config.toml` beside the profile directory and permissions
file, before connection or process launch. Missing files use the dark default;
unknown fields, malformed colors and unsupported versions fail visibly. Reads are
bounded to 64 KiB. All terminal colors, selection styling and border shapes pass
through the theme adapter. Service profiles cannot override user appearance.
The UI holds resolved styles across reconnects and profile switches. The client,
profile mappings and response extraction remain independent of appearance settings.
Themes and pane layout apply at startup; custom keybindings remain future work.

## Pane focus and layout

Pane focus is independent of the current result mode. While viewing cached content,
users can move navigation selection and return to the content selection without a
request or history change. Explicit activation continues through the same schema
validation and policy checks. Editors, forms and consent dialogs retain content
focus, and pane shortcuts cannot dismiss or accept a confirmation.

The layout module receives a rectangle and user layout settings, then assigns
navigation/content rectangles. Width and left/right placement are independent of
service profiles. A narrow or hidden-sidebar layout presents the focused pane at
full width, so keyboard focus never targets a pane the user cannot see. F4 changes
visibility for the session; it does not write configuration. Pane borders use the
existing theme accent for focus and normal border color for inactive panes.
