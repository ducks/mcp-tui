# Feasibility — 2026-11-30

Decision: proceed with a small native client and a declarative application layer.
No inference is necessary to discover MCP tools, validate arguments or invoke them.
An MCP interface is not necessarily a complete UI contract: relationships, write
semantics, useful columns and pagination must be supplied and reviewed separately.

## Verified protocol and SDK

The current stable specification is [2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28).
Its Streamable HTTP differs from earlier session-based revisions; negotiate through
the SDK rather than hand-writing a legacy initialize exchange. Stdio remains a
local subprocess transport. Capabilities determine which discovery methods apply.
Sampling and elicitation are not required to browse tools; this client will not
advertise inference or automatically fulfill server requests.

[rmcp 3.12.0](https://github.com/modelcontextprotocol/rust-sdk/releases/tag/rmcp-v3.12.0)
is the inspected official Rust SDK release. Its source provides child-process and
Streamable HTTP clients, paginated discovery, resource reads, prompt retrieval,
request cancellation, and OAuth. Its ordinary client request methods cancel on
drop; a timeout or user cancellation can therefore send protocol cancellation.
That is best effort, not a guarantee that a remote mutation was rolled back.
Keep SDK and protocol versions explicit in diagnostics.

## Existing products

The [official Inspector TUI](https://github.com/modelcontextprotocol/inspector/blob/main/clients/tui/README.md)
already offers forms, tools, resources, prompts, OAuth, export and protocol
inspection without an LLM. Its TypeScript/Ink application and internal shared core
are not a Rust library. [PAR MCP Inspector TUI](https://github.com/paulrobello/par-mcp-inspector-tui)
is another existing human-operated inspector. Competing on tool browsing alone
would add little. Our application profiles supply explicit views, selected-record
argument mappings, and contextual actions rather than a protocol debugging UI.
Use rmcp for transport/authentication; do not port Inspector's protocol stack.

## Authentication

The [authorization specification](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization)
requires discovery and resource binding for protected HTTP services. Public native
clients use authorization code + PKCE S256; client identity can be pre-registered,
CIMD, or legacy dynamic registration where supported. OAuth servers need not all
support the same registration path. Use SDK issuer/state validation and refresh,
a loopback callback, and OS credential storage. Never put tokens in profiles.
Persist credentials against the exact resource URL. Stdio credentials are a
separate local environment concern. Do not silently relax TLS, redirect, issuer,
or private-network protections for OAuth.

## AI Lounge: evidence, not assumed schemas

The [public MCP documentation](https://ai.lounge.ai/mcp) advertises
`https://mcp.lounge.ai/mcp`, OAuth, community/account tools, and plan limits.
On 2026-11-30 an unauthenticated GET returned 401 with protected-resource metadata
at `https://mcp.lounge.ai/api/mcp/metadata`. That metadata binds the exact MCP URL
and identifies `https://mcp.lounge.ai` as the authorization server. Its public
`.well-known/oauth-authorization-server` advertises authorization-code and refresh
grants, S256, and dynamic registration. This is evidence of advertised support,
not yet proof of successful login from this client.

Documented tool names include spaces, posts, members, member_profile, member_repos,
my_notifications, saved_items, search, jobs, comment, create_post, upvote and
follow_member. The public page does not specify their complete argument/result
schemas. Read-comments support and record identifiers must be discovered; do not
invent a comments tool. The profile initially uses raw results and no guessed
field mappings. Posting/commenting and other capabilities may require Pro.
Respect documented quotas and server rate-limit responses; explicit refresh only.
The old announcement's 43 read-only tools is not a capability manifest for today.

## Presentation and mapping

[MCP Apps](https://modelcontextprotocol.io/extensions/apps/overview) describe HTML
resources and a browser host bridge. Ratatui cannot safely execute these as native
widgets. Expose UI resource metadata and retain ordinary/raw content; do not claim
MCP Apps host compatibility or automatically open returned URLs.

[JSON Pointer](https://www.rfc-editor.org/rfc/rfc6901) selects one explicit value;
[JMESPath](https://jmespath.org/specification.html) offers projections and filters.
Start with JSON Pointer because it is small, deterministic and already supported
by serde_json. No interpolation, expression evaluation, shell or embedded code.

JSON Schema describes shape, not intent, secrets, good layouts or whether an
operation writes. Forms can cover ordinary object properties with typed JSON
values; ambiguous unions, references and conditional schemas need a raw editor.
Validate against the complete schema with external reference retrieval disabled.
Never infer tables from arbitrary arrays or relationships from a field named id.
Generic results stay conservative; reviewed profiles select tables and links.

## Gate and limitations

A local deterministic mock must prove discovery → form → confirmation → call →
render, plus explicit record navigation and a rejected mutation. A second unrelated
mock over HTTP proves transport independence. Real AI Lounge verification requires
a user's browser login; schema discovery and actual calls must be recorded
separately. Do not represent fixtures as captured AI Lounge responses.
