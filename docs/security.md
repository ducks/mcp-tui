# Security model and limitations

Trust boundaries: local user → profile → MCP client → remote server; local user →
child executable; OAuth browser → loopback callback → platform credential store.
Both server responses and downloaded profiles are untrusted. A profile is reviewed
configuration, never a permission grant. No LLM or agent executes its instructions.

Controls in the first slice:

- Local executable + arguments are displayed before launch. Confirmation or the
  explicit `--allow-stdio` user flag is required. No shell interpolation. Child
  environment is cleared except PATH, HOME, USER, TMPDIR and SYSTEMROOT; stderr is
  discarded so a child cannot directly paint the parent terminal. A subprocess has
  the user's OS privileges: this is consent, not sandboxing.
- User-approved reads execute on an explicit navigation/submit gesture without a
  second confirmation. All other tools require confirmation and are blocked in
  read-only mode. Grants come from `--allow-read` for this connection or the user's
  separate `permissions.toml`, keyed by exact HTTP URL and tool name. They authorize
  all valid arguments to that tool, so mixed read/write tools must not be approved.
  Stored permissions are never loaded from service profiles or server annotations.
  Changing a profile's URL does not transfer grants; no wildcard matching is used.
  Stdio grants are per-run flags, avoiding persistent executable/PATH ambiguity.
  Resource reads and prompt retrieval retain their gesture/confirmation. Remote servers can still
  lie about semantics; the protocol cannot enforce read-only server behavior.
- HTTPS for remote URLs; plain HTTP only for literal loopback/local development.
  Userinfo, query strings and fragments are rejected. No redirect following by the
  MCP HTTP client. OAuth retains SDK destination, metadata/issuer and PKCE/state
  validation. Token storage is OS-backed, resource-URL scoped, with no plaintext
  fallback. Missing keychain access fails visibly. Only one process should manage
  a resource's rotating refresh token at a time; cross-process locking is deferred.
- OAuth callback binds an ephemeral IPv4 loopback port, limits request size and
  read duration, and expires after five minutes. SDK checks callback state and
  issuer before exchanging the code. Browser opening is explicit login behavior.
  Logout clears local credentials; remote revocation uses the provider UI.
- Strip terminal control characters and bidi overrides from displayed content,
  names, errors and raw results. Never interpret server-supplied terminal escapes,
  commands, HTML or URLs. Raw means untransformed data rendered as safe text. Clipboard copying uses an
  explicit user gesture and an application-generated, base64-only OSC 52 sequence;
  server escape sequences are never forwarded.
- Schema retrieval over HTTP/file is disabled. Validate nested data against the
  complete schema, not only the visible fields. Error messages avoid echoing input
  values. Unsupported schemas fail closed with an explanation; raw editing does
  not bypass validation. This can prevent calls needing unresolved external refs.
- Forms mask likely secrets (`writeOnly`, password format, common secret names).
  Heuristics cannot identify every sensitive field. Raw editing/results are explicit
  disclosure views. Exports are user-chosen, create-new, mode 0600 on Unix, and may
  contain private data. Do not sync exports into public repositories.
- No tool calls on startup or sidebar highlighting, no polling, no automatic mutation retry.
  Cancellation/timeout does not imply rollback. Confirm remote state before retry.

Remaining work: credential-store/authorization-server fault-injection tests,
cross-process refresh serialization, runtime response/memory budgets, notification
flood controls, export hardening on non-Unix systems, encrypted optional headless
credential storage, richer secret-field classification. SDK transport size limits
are not a comprehensive application resource budget. No claim of a completed
security audit. Do not turn on dependency-level debug logs for real credentials.

F5 reconnect is explicit and reuses the already approved connection configuration.
It may restart an approved stdio process, but never retries tool calls or grants
new permissions. Failed/cancelled reconnection leaves the prior connection in place.

F6 profile switching validates each external profile before connecting. The picker
shows destinations; local executable launches require fresh approval. Read-only
mode survives switching, but initial CLI read/stdio grants do not. HTTP reads use
only the new exact destination's persistent permissions. Stdio tools switched to
in read-only mode remain blocked because no read grants transfer. To approve
stdio reads, launch that profile separately with explicit per-run flags.
A successful switch clears cached results, history and form arguments. Failed or
cancelled switches retain the old connection and data; switching never calls tools.
OAuth profiles use existing credentials; run the explicit login command if needed.

Progress is untrusted display data, never an execution instruction or proof of
success. It is matched to the SDK-generated request token, buffered with a fixed
queue bound, truncated, and sanitized. It cannot extend the configured deadline.
Dropping a progress call sends best-effort cancellation with a one-second send
limit; cancellation does not establish rollback or prevent server-side effects.
