# Local skill discovery

Skeel keeps the installed folders authoritative. The desktop app, Stdio servers, and the HTTP server use the same Rust index and scoring code. Search returns candidates or one complete main document. Only an explicit tool call can run code.

## Client examples

Each object below is the `arguments` of a `search` call.

```json
{"query":"frontend-design"}
{"query":"Unity particle effects","budget":80,"project":"game"}
{"query":"docker container images","auto":true}
{"query":"design","limit":4,"tag":"web","detail":true}
```

- A unique slug or title, case-insensitive after trimming, returns the full original UTF-8 `SKILL.md`. A slug colliding with another title is ambiguous. You'll get up to five exact choices, without unrelated matches. Use `read` with the selected slug. In list mode, literal identities sort first and broader matches can follow.
- By default a query returns up to five candidates within 36% of the leading score or higher. A blank query retains the complete list behavior. An explicit `limit`, `tag` or `detail: true` requests a list even for a unique identity. `skills.search` inside Code Mode always lists.
- `budget` is an optional positive integer for compact lists. Skeel packs complete identifiers first, then shares the remaining space between shortened descriptions. It accounts for escaping and punctuation in the serialized text using `ceil(Unicode scalar count / 4)`. It can return just the identifiers or `[]` when even the first row won't fit. Use a larger budget to distinguish that case from an empty search. The budgeted form is capped at 100 rows. Explicit full detail and selected documents take precedence over a list budget.
- `auto` defaults to false. With it enabled, only a well-separated, supported match can bypass the list. A typo, standalone tag, nearest vector, project preference or prior selection alone cannot trigger that path. Rejection falls back to suggestions or `[]`. Loading does not run scripts.
- A missing slug in `read` returns an error and up to three suggestions. A missing reference never substitutes another file. Request a reference explicitly with `{"skill":"my-skill","path":"references/guide.md"}`. The usual 2 MiB file limit still applies. Oversized files produce an error. Only explicit `offset` and `length` slice the response.

## Resolve

Skip discovery for ordinary work that needs no skill. Use `read` for one known slug. Call `resolve` with a query or a list of independent requests for everything else. The server checks all requests against one index transaction. It normalizes case and surrounding whitespace for lookup. Repeated inputs share a lookup. An exact identity still goes through the ambiguity check. Matching never invokes a script.

```json
{"query":"design-kit"}
{"queries":["unity-sparks","unity-sound","unity-sparks","missingxyz"],"auto":true}
```

Use exactly one of `query` or `queries`. Each batch accepts 1–8 nonblank requests of at most 512 Unicode characters each. Check `result.isError` first.

- For one request, including a one-element array, read the first text block. It contains the original document, a JSON shortlist, a retained marker or the message `No match. Retry only with new details.`
- For multiple requests, parse the first text block as JSON. `matches` follows input order. Each entry is a slug, a shortlist, a retained marker, or `null` for a miss. `files` names the following text blocks in order. For the example above, a library containing both exact IDs could return `{"matches":["unity-sparks","unity-sound","unity-sparks",null],"files":["unity-sparks","unity-sound"],"null":"No match. Retry only with new details."}` followed by two unmodified documents. Consume all blocks and avoid repeating a delivery. There is a 2 MiB limit per file and a 4 MiB limit on combined document bytes. An oversized batch fails as a whole.
- Without a configured auto preference or `auto:true`, approximate results are lists of up to five candidates. Tags that repeat a visible word are omitted. Use `read` with a chosen slug and fetch references only when needed. A positive `budget` is shared across shortlists. If a list does not fit, `{"choices":[],"more":2}` means two candidates were withheld. Raise the budget before deciding there are no matches. The estimate covers the candidate arrays, excluding the manifest, omission markers and selected files.
- `auto:true` permits high-confidence delivery under the same evidence checks as `search`. The process owner can opt in for `resolve` with `SKEEL_AUTO_RESOLVE=1` or the Stdio profile below. Explicit `auto:false` always wins. The manual tools keep their defaults.
- **Playground → resolve** previews the Rust implementation in the desktop app. The preview has its own auto toggle. It does not record an MCP call or token savings.

### Confirmed context reuse

Clients that know which complete documents the model still has can supply an opaque context ID in `params._meta`. Give each active window a distinct ID of at most 128 bytes and rotate it whenever context is dropped or compacted. Use the same session and project on all calls. HTTP requires the session header. A client multiplexing Stdio should also provide a distinct session hint per client.

```json
{
  "name": "resolve",
  "arguments": {"query":"unity-sparks"},
  "_meta": {"skeel.azks.fr/context":"window-7"}
}
```

A successful complete delivery may include `result._meta["skeel.azks.fr/receipts"]`, a map from slug to opaque receipt. For a subsequent `resolve`, send up to 64 receipts in `params._meta["skeel.azks.fr/retained"]` alongside the original context **only for files still fully available to the model**. Keep this metadata out of the model prompt. A hit returns `{"retained":"unity-sparks"}`. Use an explicit `read` to force a fresh copy. A previous successful call alone never suppresses delivery.

Skeel rereads the selected main file and verifies the slug and actual bytes with SHA-256, including same-length edits. It also checks the session, project, context and access mode. Receipts expire after 30 minutes or eviction from a 512-entry in-memory queue. A restart loses the queue. Missing confirmation, changes or an expired receipt give a full delivery. The protocol works without any client support. The Codex benchmark makes no assumption that Codex echoes receipts. See the [separate simulated replay](../benchmarks/discovery/RESOLUTION.md).

## Codex tool calls

For a server registered as `skeel`, Codex can call `tools.mcp__skeel__resolve({queries})` directly or use `tools.mcp__skeel__read({skill})` to read a specific slug. The Codex initialization hint advertises only `resolve`. After `initialize` from `codex-mcp-client` over Stdio, an unbudgeted shortlist includes the qualified `read` signature in `select`. A single list becomes `{"choices":[...],"select":"tools.mcp__skeel__read({skill})"}`. For a batch, `select` is a field on the manifest. Exact results, negative answers and budgeted lists keep their normal format. Other clients receive a generic hint. A client name never changes permissions. Reconnect after updating the binary. **Settings → Updates → Install guide** refreshes managed guides and leaves edited guides alone. The shared English guide contains no project identifiers.

A native catalog can answer some tasks in fewer model steps. With MCP, another step to inspect tools or choose among candidates may repeat the full conversation context. Compare total input, cached input, noncached input, output and correct deliveries separately. The [live comparison](../benchmarks/discovery/RESOLUTION.md) includes ordinary tasks, a specialized project and tasks outside that project. It excludes the optional on-disk guide.

### Experimental Codex prompt hints

A client that knows a few likely IDs can often request the right files in a single `resolve` call. The optional `skeel --codex-hint` command reads one [Codex UserPromptSubmit event](https://learn.chatgpt.com/docs/hooks) from standard input. It returns up to three candidate IDs as data in `additionalContext`, or an empty JSON object. There is no automatic hook registration. The app, HTTP clients and ordinary Stdio sessions keep their existing behavior.

The command opens an existing local index read-only. It ignores project boosts, preferences and history when making suggestions. It accepts a unique identity, or requires two distinct matching words or concepts from visible metadata. Recognized compound requests require a separate match for each part. Aliases count once. The command checks the proposed folders' file metadata against the indexed manifests. It skips malformed events, prompts over 4096 bytes, several forms of negation, ties, stale candidates and unavailable indexes. It cannot detect every ambiguous request or an unindexed addition. A hint is fallible. Codex still chooses whether to call MCP, which resolves against the current library and returns the original instructions. An empty hint leaves normal discovery available.

**Privacy.** Enabling this hook gives a local process access to each submitted prompt in its scope. It sends no network request and records no query, usage metric or project selection. The model can see the suggested IDs and the fixed guidance even if it never opens a skill. IDs can reveal private project names. Enable this only where that disclosure is appropriate. No script is run from a skill.

To try it in one trusted project, use a build with this flag, register the Stdio server as `skeel` and let normal MCP discovery initialize the index. Use the same library for both processes. When using a custom `SKEEL_HOME`, set it to the same absolute path in both environments. A variable configured only inside an MCP server entry does not configure a client hook. The example assumes a Windows binary in a path without spaces.

```json
{
  "hooks": {
    "UserPromptSubmit": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "C:\\Tools\\Skeel\\skeel.exe --codex-hint",
            "timeout": 2
          }
        ]
      }
    ]
  }
}
```

Replace the example path with the absolute path to the reviewed executable. Merge just this entry into the project's `.codex/hooks.json` and preserve existing hooks. Review it in Codex with `/hooks` before use. To opt out, disable it there or remove that entry. A released build without the flag may open the desktop window. [Measurements and limitations](../benchmarks/discovery/HINTS.md) cover a replay of the context, with the local command and model tested separately.

## Projects

Open **Settings → MCP server → Search profiles**. Name a project, set technologies, categories, preferred skill identifiers and priority collections, then save. Collections come from the user's saved library collections. Set the same ID in the editor's server environment, or supply `project` on `resolve`, `search` and `read`. A process-level `SKEEL_PROJECT` wins over arguments, followed by `params._meta["skeel.azks.fr/project"]`. Without a project the ordering is neutral. Project names are ranking preferences, never access controls.

For example, the following is the `projects` field of `~/.skeel/settings.json`. The settings UI preserves other fields.

```json
{
  "game": {
    "technologies": ["Unity"],
    "categories": ["gameplay","vfx","audio","performance"],
    "collections": ["Game tools"],
    "preferred": ["unity-cli"],
    "autoResolve": true,
    "codexGuide": true,
    "history": false
  },
  "mobile": {
    "technologies": ["Rust","Tauri","Kotlin","Android"],
    "categories": ["mobile","accessibility","design"],
    "collections": [],
    "preferred": [],
    "history": true
  }
}
```

The two new switches default to off. To enable them for a particular Stdio connection, bind the profile in the editor's server environment, for example in the Codex configuration below. Reconnect after changes. Caller-provided project arguments can affect ranking, but cannot activate the private guide or the server's automatic preference.

```toml
[mcp_servers.skeel.env]
SKEEL_PROJECT = "game"
```

`codexGuide` sends up to four valid, installed, unambiguous preferred IDs to Codex at startup, within a 54-byte identifier budget. Priority collections can also contribute. Enabled history can influence their order. Enabling this shares those IDs with the model even on ordinary tasks. Neither descriptions nor file contents are included. The guide is omitted on HTTP and for other clients. If validation takes over 1.5 seconds on a cold or busy index, initialization completes without these IDs. Indexing continues and lookup still checks the library. Reconnect once the index is ready to pick up optional IDs. `autoResolve` is independent of this hint.

A technology or category match adds up to 9%, a preference or collection match up to 10% and history at most 4%. The boosts only apply to already retrieved candidates. They cannot exclude other topics or establish confidence. History is off by default. When enabled it stores a hashed project key, successful selection slugs, bounded counts and last-use times in SQLite. It retains up to 128 distinct slugs per project with at most four credited selections per slug. The UI clears the project's entries on disabling or deleting the profile. A cache rebuild can also clear this optional history. No search query, editor transcript or file body is saved in history or activity.

## Index lifecycle

[The store](../src-tauri/src/store.rs) owns a lazily opened [SQLite index](../src-tauri/src/index.rs). For the standard layout the file is `$SKEEL_HOME/search-v1.sqlite3`, next to `skills/`. The default home is `~/.skeel`. The index contains private content, including FTS text, metadata and local paths. Protect the entire directory like the library, including the WAL and quarantined files. It has no application-level encryption.

1. The first open registers a recursive filesystem watcher, checks the database, and reconciles the tree against the last stored manifest. At most six workers read changed documents through bounded queues. One writer commits them in deterministic slug order. A restart still checks file metadata. It skips reading unchanged Markdown.
2. The manifest covers relative membership through file paths, sizes and timestamps. Unix also includes inode and change time. A SHA-256 digest covers indexed text, metadata and references. The stored document hash also feeds harness copy detection. The existing content and slug classification cache remains in place. Changes to the embedded model data invalidate the index.
3. App installs, GitHub replacements and restores, and deletes explicitly invalidate their slugs. Watchers coalesce other changes per slug. A query reconciles queued events before opening its read snapshot. New names can be detected through directory metadata. Event overflow requests a full metadata check. If watching cannot start, the next access after two seconds runs a reconciliation. Delivery of external changes is asynchronous. A tool preserving all timestamps and sizes while rewriting files offline can evade the manifest. Rebuild the index in that case.
4. SQLite WAL, a busy timeout, immediate writer transactions and read snapshots coordinate processes. Triggers update the revision, active count and estimated main-document token total with the same transaction as the search postings. A replacement can advance the revision twice. It remains invisible until commit. Metrics obtain the scalar total without enumerating the library. One exact identity query uses the slug and title indexes. Only the selected file is opened on a stable warm request.
5. Opening checks SQLite pages, both FTS indexes, counts and the token sum. Corrupt databases are closed and moved aside under a timestamped `search-v1.bad-*` name under a recovery lock. Skeel rebuilds from skills. Lock contention and permission errors are not treated as corruption.

### Rebuild or roll back

Quit the desktop app and close MCP processes first. Back up the entire Skeel home, including settings and activity. To rebuild, move the derived `search-v1.sqlite3` file and any `-wal`, `-shm`, or `-journal` siblings together to a private backup folder. Restart Skeel. Rebuilding does not edit skill files. To roll back, run the previous executable against the original folders. It ignores the index. Keep a settings backup since a save with an older client can drop new fields. Legacy activity counters and the original JSON layout remain usable. A previous executable will not enforce these new access controls.

## Retrieval and accuracy

[SQLite FTS5](https://www.sqlite.org/fts5.html) indexes slug, title, tags, description, body and reference evidence. Column weights are 9, 8, 5, 4, 1 and 0.8. Reference evidence includes file names and up to 32 Markdown, MDX, RST or plain-text files in `references/`, within 128 KiB per skill. Scripts and binary attachments are never executed for indexing. No text is uploaded. Detailed previews use a bounded body excerpt. The selected file is always read from its original location through path confinement.

[The ranker](../src-tauri/src/discovery.rs) combines accent-folded lexical evidence, weighted BM25, trigram label retrieval plus bounded edit distance, and sparse local embeddings. The [existing multilingual tagger](../src-tauri/src/tagger.rs) projects evidence onto learned topic centroids. [Additional multilingual concepts](../src-tauri/data/concepts.tsv) distinguish tasks inside broad topics. Both queries and documents use the same L2-normalized coordinates. The document vector uses title, slug, tags and description. Full body and reference text contribute through FTS. There is no runtime model download.

For ordinary discovery each lexical and spelling shortlist holds up to 64 candidates, plus bounded postings for the eight strongest semantic dimensions. Reranking uses cosine similarity, token coverage, label and description evidence and spelling distance. A full manual listing has different limits. Sparse vectors are useful for supported domains and languages. Unseen paraphrases can still miss. The [CPU comparison](../benchmarks/discovery/README.md#encoder-choice) did not justify bundling a second neural runtime.

The auto gate requires at least two distinct title or description anchors, coverage of every retained term, cosine of at least 0.65, an unpersonalized score of at least 3.2 and a runner-up below 60% of the leading score. Another fully covered candidate vetoes loading. Several conjunctions, negations and lists also veto it. These are heuristics, not probabilities. They were selected on the validation split. Keep manual selection for consequential workflows.

## Accounting

The app reports **estimates for tool response text**. A `resolve` batch shares one baseline. Every returned text block counts, including the manifest. A response containing only confirmed reuse earns no new full-library baseline. It compares with loading each installed main document once per discovery. References, list output and selected instructions consume tokens. Oversized responses floor the savings at zero. An empty successful search still represents a comparison with a hypothetical full load. Errors and mutations get no standalone savings. A follow-up reference alone earns no new full load. Resetting activity changes the generation and invalidates outstanding associations. A file lock plus atomic replacement keeps existing JSON counters usable by HTTP and Stdio.

Use a stable session and a distinct discovery ID for overlapping tasks, for example on every related `tools/call` request.

```json
{
  "name": "search",
  "arguments": {"query":"Kotlin layouts","budget":90},
  "_meta": {
    "skeel.azks.fr/session": "editor-a",
    "skeel.azks.fr/discovery": "task-17",
    "skeel.azks.fr/project": "mobile"
  }
}
```

Stdio normally has its own process. For HTTP, echo the `Mcp-Session-Id` returned on initialization. It takes precedence over the session hint. A discovery ID groups retries and multiple reads. Without an explicit ID, the latest matching result set is used within that session and project. Anonymous clients sharing one HTTP endpoint cannot reliably distinguish simultaneous discoveries without IDs. These associations stay in RAM, expire after five minutes, and are limited to 256 active scopes per server. They require a consistent local day and model, and do not cross server restarts. A metrics write by another editor no longer cancels them.

Activity excludes tool schemas, model reasoning, transcript replay and provider caching. Its USD amounts use configured input rates, so they are financial estimates. The benchmark separately records tokenizer counts for actual strings and provider counters for complete Codex turns. Even a 99.7% reduction against a hypothetical full library would apply only to that comparison.

## Access controls

- Start Stdio with `--mcp-stdio --read-only`, or set `SKEEL_READ_ONLY=1`. Only `search`, `resolve` and `read` are advertised and accepted. The dispatcher checks individual calls and batch items. Denying `execute` also denies its script bridge.
- In the app, **Read-only HTTP** applies to the next HTTP request without a restart. `SKEEL_HTTP_READ_ONLY=1` also forces this policy. The global read-only flag always wins.
- HTTP binds to `127.0.0.1`. It validates Host, the existing local Origin allowlist and JSON content type before dispatch. Browser-origin requests without a configured writer token are limited to reading. As with other [local MCP transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports), loopback alone is not authentication.
- To require credentials on `/mcp`, set `SKEEL_HTTP_TOKEN` for trusted writers and/or `SKEEL_HTTP_READ_TOKEN` for readers in the desktop process environment. Use different, randomly generated secrets. Clients send `Authorization: Bearer <token>`. If only a reader token exists, no HTTP client can write. If neither exists, ordinary local clients without an Origin retain full access by default for compatibility. `/health` exposes aggregate counts without a bearer token. Session IDs confer no authority.
- Read-only still grants access to the shared skill contents. Use a separate `SKEEL_HOME` for stronger library separation. Grant the full tool set only to trusted clients. Neither discovery nor auto selection invokes `execute`, `install` or `uninstall`.
