# Roadmap

## First vertical slice

- SDK-backed stdio and HTTP discovery and calls.
- Basic schema fields plus raw JSON, full validation, user confirmations.
- Profiles with explicit result extraction, columns, selected-record bindings.
- Browser OAuth and platform credential persistence.
- Two independent deterministic services and a real authenticated Lounge check.

## Browsing implemented

- Explicit user read grants, one-key profile navigation, cached Back and argument editing.
- Safe Markdown text and declarative discussion/comment sections.
- Profile-mapped server search; offset/cursor pagination and explicit limit growth.
- Approved-read refresh retaining selection by configured record key and old data on error.
- Explicit reconnect without call retries and in-app external profile switching.
- Typed enum/boolean form controls, required markers and explicit unset.
- Local loaded-row filtering that preserves contextual action bindings.
- User-configured themes, border styles and selection colors.
- Explicit pane focus, independent pane renderers and configurable sidebar layout.
- Synthetic offline demo and asciicast recording workflow.

## Next: make everyday browsing comfortable

- Verify Lounge response layouts and deepen contextual navigation only where its
  tools expose the needed operations. Keep account/plan restrictions visible.
- Richer multiline editing. Nested object/array forms, typed enum/boolean controls,
  required-field markers and explicit unset are implemented.
- Rich Markdown styling and interactive JSON trees. Local result filtering is implemented.
- Additional service profiles with verified pagination contracts.
- List-change notifications; request elapsed time, tool progress and local
  connection-closure feedback are implemented.
- Rate-limit-aware caching beyond the current explicit read refresh and history.
- Config import for common `mcpServers` JSON as a reviewable operation, not implicit
  loading of someone else's executable or environment.

## Hardening and release

Mock OAuth server tests for PKCE/state, issuer, refresh, expired consent and keychain
failure. Exercise actual terminal resizing, narrow layouts, screen readers, Windows
and macOS credential stores. Add CI evidence, release artifacts and install tooling.
Only mark MVP complete when the real integration and security gates are demonstrated;
local fixture tests alone do not satisfy the AI Lounge criterion.

## Future

Community profiles, profile authoring assistance, optional MCP Apps browser host,
explicit cross-server workflows. No inference, agent orchestration, scraping or
marketplace in the initial product.
