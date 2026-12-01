# ADR 0001: native client with declarative application profiles

Status: accepted, 2026-11-30.

Use the official rmcp client SDK beneath a reusable Rust library; the Ratatui
binary owns interaction and terminal lifecycle. Start with modules in one package
and expose a library target. Split crates when consumers justify that overhead.
Use JSON Pointer for explicit extraction and selected-record argument bindings.
Profiles are data, deny unknown fields, and never authorize tool execution.
Every tool call requires a user gesture and confirmation; read-only mode permits
only tool names separately approved by the user, scoped to the current connection.
No automatic refresh in the first slice. Keep raw responses available.

Alternatives: fork Inspector (TypeScript/Ink, large application inheritance),
write an MCP stack (unnecessary protocol and OAuth risk), use JMESPath (more
expressive than the initial navigation needs), infer navigation from IDs (unsafe
and semantically unreliable). None offers the same small, inspectable contract.

Consequences: users can get a generic interface immediately, but curated profiles
need verified schemas. HTML MCP Apps are metadata-only. OAuth remains SDK-backed,
with application-owned callback handling, credential storage and consent.
