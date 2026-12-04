# AI Lounge integration evidence

Verification performed from this client after the user completed browser consent.
No LLM or agent participates in the application's MCP request path. The development
assistant orchestrated verification; `mcp-tui` itself directly calls the SDK.

- Endpoint: `https://mcp.lounge.ai/mcp`.
- Dynamic registration + PKCE browser callback completed successfully.
- Credentials were persisted to the OS credential store, then a separate process
  connected successfully without another login. Automatic refresh is SDK-supported
  but token expiry/refresh has not yet been forced against the real provider.
- Negotiated protocol: `2025-11-25`; server `ai-lounge` version `1.0.0`.
- Advertised: 53 tools, 5 prompts; no resources or resource templates.
- Read-only probes: spaces, a public updates post, full post with comments, public
  members. Account-private tools and real mutations were not called.

## Verified mappings

Results are JSON strings in `/content/0/text`, not structuredContent. The first
observed spaces response had `welcome`, `try_asking`, `result`; subsequent responses
were arrays directly. Profile decoding is explicit, with `/result` then root as a
fallback. It is not a heuristic applied to every server.

| View | Tool argument | Response fields used |
| --- | --- | --- |
| Spaces | no required arguments | slug, name, members |
| Posts | space (slug/name), limit | id, title, author, comments |
| Full discussion | post_id | title, author, author_handle, body, url, comments |
| Members | limit; optional q/city/persona | name, handle, headline |
| Member profile | handle (advertised schema) | raw, response mapping not yet verified |

The posts schema documents `post_id` for full content/comments; the full-post
response does not include its own ID, but does carry a URL. Reply and vote forms
bind that URL to their advertised `post` argument. No writes were performed.
Comments observed contain author/body/upvotes, not IDs; do not invent reply_to
or comment_id mappings. Member profile and follow forms use the verified handle.
Member repositories have keyword/category/language/sort inputs, but no member-handle
filter was advertised: do not imply a selected-member repository relationship.
`my_notifications` is unread notification/message **counts only**, not a feed.

Other documented views remain raw until verified. Missing tools are reported by
`doctor` and excluded from curated navigation. Generic tools remain available.
Server errors and limit messages retain a raw view rather than being forced into
a table. User-approved reads run on navigation; other tools require confirmation and
read-only mode blocks them. `comment` and `create_post` may require Pro.

The public documentation describes limits; live responses remain authoritative.
No background polling or tool auto-execution is enabled. See [public docs](https://ai.lounge.ai/mcp).

## Reproduce

`cargo run --example discover -- profiles/ai-lounge.toml` prints only advertised tool schemas.
`cargo run --example lounge_probe` performs the explicit public read-only probes.
Both require an existing login. Probe output can contain member content: keep it
private. Captured account responses and credentials are not committed here.

## Browsing schema verification, 2026-12-03

Authenticated discovery again advertised `q` and `limit` on both `posts` and
`members`, plus required `q` and optional `limit` on `search`. Posts also advertise
`space`, `author`, `days`, `type`, and `post_id`. Neither posts nor members exposes
an offset/cursor parameter. Profiles map `/` to `q` and `]` to increasing `limit`
with a client ceiling of 100; this is not a promise of exhaustive pagination or a
verified server maximum. No new member content was captured in this schema check.

Discussion sections use the previously observed body and comment author/body/upvotes
fields. Formatting and controls are tested with synthetic data, not committed
account responses. No real writes were performed.
