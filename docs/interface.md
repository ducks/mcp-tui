# Terminal interface

```
mcp-tui · AI Lounge · Confirm every operation
https://mcp.lounge.ai/mcp
┌ Navigation ─────────┬ Spaces ───────────────────────────────┐
│ Spaces             │ topic                                  │
│ Posts              │ ...                                    │
│ Members            │                                        │
│ Repositories       │ o Browse posts                         │
│ Unread counts      │                                        │
│ Saved items        │                                        │
│ Search             │                                        │
└────────────────────┴────────────────────────────────────────┘
j/k Navigate   Enter Open   / Search   ? Help   q Quit
```

Enter opens an approved read directly when its arguments validate. F2 opens its
form first. Missing arguments or an unapproved tool open the form; x submits,
and unapproved calls require y to confirm. Raw JSON is available with
r; Enter saves a field and Alt+Enter inserts a newline. Strings are plain text;
other field values use JSON. Enum choices and constraints are shown in the selected
field's schema. Nested values currently use JSON rather than recursive widgets.

Result screens support raw response toggle, explicit export, and history. Profile
action keys transfer selected-record fields to another view. Approved reads open
directly; other operations retain form review and confirmation. Status reports errors, unavailable mappings and
cancellation uncertainty. The initial theme uses a dark background with high-contrast text.
This mockup shows intended layout, not an assertion that every Lounge mapping is
available before discovery. See integration notes for verified behavior.
