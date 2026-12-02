# File channel for RealmPulse fights (`/api/combat/sv`)

Status: **implemented 02.12.2026** — server (`site/api_combat_sv.go`) and client
(`Uploader::upload_combat_file` in the core, the `upload_combat` command in the
window, `wowrealmpulse combat` in the CLI).

What it turned into (the difference from the original proposal: parsing is
synchronous, no queue — the combat file is ~60 KB versus tens of megabytes of SV):

```
POST /api/combat/sv
Authorization: Bearer ***
multipart/form-data, field "combat" ("sv" is accepted too), gzip by magic bytes
→ 200 {ok, runs, runs_new, runs_skipped, encounters, entries, spells,
       empty_runs, invalid_runs, truncated, gzip_input}
   401 without a key / with a revoked one, 400 for an unparsable file, 413 / 429 on limits
```

The counters come back immediately, there is no status polling. Runs are cut into
batches of `combatMaxRuns` (25) already on the server; dedup by
`(user_id, client_run_id)` makes a repeated upload safe.

## Why this and not the JSON channel

`POST /api/combat` takes ready-made JSON: `runs[] → encounters[] → entries[]`,
limited to 25 runs per request, 20 spells and 40 entries per fight. That JSON is
built today by `scripts/upload_combat.py` (308 lines) — that is, parsing
`RealmPulse.lua` happens on the client.

While there was one client (my Mac) that worked. For an application other players
download it means: every installer would have to carry a tolerant Lua parser and
repeat the slot layout in Rust. Tests would catch it, but maintaining two
implementations of the format is extra work and one more source of divergence.

## Proposal

Add file intake to the site, modelled on `/api/sv`:

```
POST /api/combat/sv
Authorization: Bearer ***       (the key stays mandatory: fights belong to a user)
multipart/form-data, field "combat", gzip by magic bytes
→ 202 {ok, upload_id, sha256, status: "queued", status_url}
GET /api/combat/sv/status?id=&sha256=
→ {status: queued|running|done|failed, runs_new, runs_skipped, encounters, entries, error}
```

Why the server side is cheaper:

1. `site/sv.go` already has a **universal** tolerant Lua parser
   (`svParser.parseValue/parseString/parseTable`) — it reads any tables, not just
   NearbySpy.
2. `combatIngest` on the server already accepts a parsed structure; only a
   "Lua → `combatPayload`" layer is missing, that is, a port of `build_payload()`
   rather than of the parser.
3. The client stays thin: downloaded → sent → asked for status. One and the same
   path for the app, curl and a future web form.
4. The `rp_…` key is checked on the server as before: privacy does not change.

## What to keep in mind when implementing

- `RealmPulse.lua` is written by the same rules as `NearbySpy.lua`: only on
  logout/`reload`, and the file may be truncated in the middle → the parser must
  be tolerant (in Go it already is).
- Dedup: today `combatIngest` skips runs by `started`; for a file channel a
  `sha256` at queue level, as in `/api/sv`, also makes sense.
- Limits: the same IP buckets as `/api/sv`, plus the `rp_…` check before the body
  is read.
- Rollout order: the server first (the endpoint lives, the client does not know
  about it), then the client release with the combat tab enabled.
