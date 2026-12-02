# mcp-tui

Rust application frontend for MCP, without inference. Read docs/architecture.md,
docs/profile-spec.md and docs/security.md before changing their boundaries.
Use rmcp for protocol/auth; keep src/client.rs independent of Ratatui.
Never invent AI Lounge schemas or commit credentials or authenticated captures.
Profiles are declarative data and cannot grant approval or execute code.
Keep untrusted terminal content sanitized, including errors, labels and raw views.
Run make check. Test transports against local fixtures; real account writes require
specific user authorization. DateVer releases bump Cargo, lock and Nix versions
together; make release checks/builds and tags locally, never publishes.

Always keep application logic modular and reusable across services. Use external
service-specific configuration for names, endpoints, defaults and workflows.
Repository profiles are examples only.
