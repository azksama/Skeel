# Skill resolution measurements

Windows, 30 December 2026. [Commands and fixture definitions](README.md#resolution-benchmark) · [Raw JSON](results/resolution) · [Protocol](../../docs/discovery.md#resolve).

These measurements compare the indexed build in the workspace before this change (`5978dccace5d3068fc7fcc549cdad7cd7460cd68b707e3e464d3b8bd21de6bef`) and the final resolver (`de053b9c2ce93640e5b108b3124edc4badac234e14ec34a03002451dfad02e1b`). The [older 0.3.1 comparison](RESULTS.md) uses a different control.

## At a glance

Provider input per group of four retrieval tasks, or two ordinary prompts. The percentages compare each new mode with native Codex. The profile uses Unity preferences plus automatic resolution. Each row represents a small synthetic sample. The separate [live results](#live-codex-comparison) include the cached and uncached counts and the inline baseline.

| Skills | Native | Before | Standard | Δ native | Profile | Δ native |
| --- | --- | --- | --- | --- | --- | --- |
| 100 | 96409 | 130876 | 119228 | +23.7% | 82736 | -14.2% |
| 1000 | 263309 | 155007 | 145281 | -44.8% | 82711 | -68.6% |
| 10000 | 263569 | 130354 | 119205 | -54.8% | 130742 | -50.4% |
| 100 test | 96444 | 130276 | 131195 | +36.0% | 107556 | +11.5% |
| 100 ordinary | 27273 | 23283 | 23283 | -14.6% | 23327 | -14.5% |

All 40 turns using the final binary passed the answer and file-delivery checks. Relative to an empty project the ordinary prompts used +24 input tokens each in standard mode and +46 with the profile. The optional profile can help when project IDs fit the task. Recheck outside that domain before enabling it broadly.

## Model-free Stdio workload

Each row covers the same 241 tasks, including 236 positive intents and 32 negative intents. The fixtures include multilingual queries, typos, duplicate titles, combined requests and repeated targets. The control searches once per intent. Resolve groups the intents. The auto arm explicitly sends `auto:true`. A deterministic selector reads only expected files present in returned choices, once per task. The harness checks the full bytes and flags any wrong direct delivery. Recall therefore measures availability to the selector. A human or model may still choose poorly.

| Skills | Mode | Calls | Args | Text | Total | Δ | Reads | Direct | Wrong | Top 1 | Recall | Empty negatives | Task ms p50 / p95 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 100 | before | 428 | 5721 | 21998 | 27719 | +0.0% | 241 | 78 | 0 | 234/236 | 238/238 | 31/32 | 14.14 / 22.40 |
| 100 | resolve | 401 | 5719 | 21177 | 26896 | -3.0% | 238 | 78 | 0 | 234/236 | 238/238 | 31/32 | 16.43 / 23.86 |
| 100 | auto | 364 | 6212 | 19265 | 25477 | -8.1% | 238 | 115 | 0 | 234/236 | 238/238 | 31/32 | 8.98 / 17.68 |
| 1000 | before | 428 | 5721 | 22159 | 27880 | +0.0% | 241 | 78 | 0 | 234/236 | 238/238 | 30/32 | 13.85 / 22.95 |
| 1000 | resolve | 401 | 5719 | 21300 | 27019 | -3.1% | 238 | 78 | 0 | 234/236 | 238/238 | 30/32 | 16.21 / 26.95 |
| 1000 | auto | 364 | 6212 | 19388 | 25600 | -8.2% | 238 | 115 | 0 | 234/236 | 238/238 | 30/32 | 12.23 / 25.70 |
| 10000 | before | 428 | 5721 | 22160 | 27881 | +0.0% | 241 | 78 | 0 | 234/236 | 238/238 | 30/32 | 13.85 / 22.21 |
| 10000 | resolve | 401 | 5719 | 21303 | 27022 | -3.1% | 238 | 78 | 0 | 234/236 | 238/238 | 30/32 | 15.31 / 23.07 |
| 10000 | auto | 364 | 6212 | 19391 | 25603 | -8.2% | 238 | 115 | 0 | 234/236 | 238/238 | 30/32 | 9.20 / 23.50 |

Args counts serialized tool names and arguments. Text counts all returned blocks including lists, files and manifests. Both use o200k_base. Transport fields and provider context are excluded. The oracle uses the expected labels only after gathering the returned candidates. A nonempty negative represents a suggestion. The wrong column counts incorrect direct deliveries. Counts cover one library size at a time.

## Persistent index with metrics enabled

The established search endpoint runs the exact and ranked probes on the same fixtures, with 20 iterations of each warm probe. Timing covers Stdio including metrics. Cold includes initial indexing. Restart uses a previously populated index. CPU is summed over 20 warm exact calls. RSS is the maximum sampled process working set for those calls. Disk measures the closed index. The final run overlapped other isolated benchmarks. Treat latency differences as descriptive.

| Skills | Build | Cold ms | Restart ms | Exact ms p50 / p95 | Rank ms p50 / p95 | 2 clients ms p50 / p95 | Main reads / exact | Baselines for 2 clients | CPU ms | RSS MiB | Disk MiB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 100 | reference | 86 | 24 | 11.03 / 12.41 | 11.43 / 13.92 | 11.90 / 17.30 | 1 | 2.0 | 46.88 | 13.48 | 0.23 |
| 100 | revision | 79 | 25 | 7.76 / 9.75 | 7.51 / 9.05 | 10.86 / 16.98 | 1 | 2.0 | 62.5 | 14.07 | 0.23 |
| 1000 | reference | 779 | 65 | 11.77 / 13.15 | 11.40 / 12.67 | 13.55 / 17.79 | 1 | 2.0 | 78.12 | 15.56 | 1.48 |
| 1000 | revision | 872 | 103 | 7.59 / 8.47 | 8.77 / 11.88 | 12.89 / 17.20 | 1 | 2.0 | 109.38 | 16.14 | 1.48 |
| 10000 | reference | 7433 | 484 | 11.59 / 13.66 | 9.33 / 10.44 | 11.06 / 15.58 | 1 | 2.0 | 62.5 | 19.52 | 13.56 |
| 10000 | revision | 10480 | 594 | 9.15 / 10.94 | 8.27 / 9.29 | 12.96 / 18.67 | 1 | 2.0 | 62.5 | 20.08 | 13.56 |

The JSON also records edit, deletion and restoration latency, OS I/O operations and cold CPU. The additional validation and test splits retain their original labels and thresholds.

| Build | Split | Top 1 | Recall | Miss | Empty negatives | Wrong direct | Direct |
| --- | --- | --- | --- | --- | --- | --- | --- |
| reference | validation | 1.0 | 1.0 | 0.0 | 1.0 | 0 | 2 |
| reference | test | 1.0 | 1.0 | 0.0 | 1.0 | 0 | 3 |
| revision | validation | 1.0 | 1.0 | 0.0 | 1.0 | 0 | 2 |
| revision | test | 1.0 | 1.0 | 0.0 | 1.0 | 0 | 3 |
| auto | validation | 1.0 | 1.0 | 0.0 | 1.0 | 0 | 5 |
| auto | test | 1.0 | 1.0 | 0.0 | 1.0 | 0 | 5 |
| budget | validation | 1.0 | 1.0 | 0.0 | 1.0 | 0 | 2 |
| budget | test | 1.0 | 1.0 | 0.0 | 1.0 | 0 | 3 |

### Serial comparison of the two entry points

Both versions were rerun sequentially after the builds and model runs finished. The control calls search. The final binary calls resolve. Both receive identical unfiltered queries. Each cell covers 40 warm probes or six requests for the two-client checks. All durations are in milliseconds. Each edit measurement runs until a lookup observes the new version. Each pair of interleaved discoveries earned exactly two baselines.

| Skills | Tool | Cold | Restart | Exact p50 / p95 | Rank p50 / p95 | 2 clients p50 / p95 | Edit | Delete | Restore | Reads / exact |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 100 | search | 123 | 26 | 8.65 / 9.77 | 8.69 / 9.35 | 10.91 / 15.11 | 12.124 | 6.735 | 10.123 | 1 |
| 100 | resolve | 115 | 26 | 7.29 / 8.67 | 7.16 / 8.21 | 11.38 / 16.72 | 11.517 | 6.621 | 7.41 | 1 |
| 1000 | search | 781 | 66 | 8.59 / 9.48 | 8.67 / 9.63 | 11.33 / 16.59 | 7.272 | 8.441 | 7.605 | 1 |
| 1000 | resolve | 720 | 69 | 7.03 / 8.35 | 7.13 / 8.18 | 10.45 / 16.46 | 6.987 | 8.561 | 7.22 | 1 |
| 10000 | search | 8174 | 490 | 8.80 / 9.94 | 8.69 / 9.62 | 11.48 / 16.66 | 11.83 | 7.143 | 7.912 | 1 |
| 10000 | resolve | 7440 | 507 | 7.24 / 8.52 | 6.96 / 8.78 | 11.39 / 17.02 | 13.302 | 6.706 | 7.252 | 1 |

## Confirmed reuse in a simulated client

Two interleaved editors make 32 calls each for four deliberately long synthetic documents. They rotate context halfway, change one file without changing its length and issue a forced read. The harness compares every delivery with the expected bytes and verifies the previous copy on every hit. Handshake bytes count serialized context and receipt objects separately. File reads include reindexing after the edit. The client keeps receipt metadata outside model context. No Codex session savings are inferred from this replay.

| Mode | Reuse hits | Args | Text | Total | Main reads | Handshake bytes | Call ms p50 / p95 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| before | 0 | 832 | 37814 | 38646 | 66 | 0 | 9.16 / 13.74 |
| resolve | 0 | 832 | 37814 | 38646 | 66 | 0 | 9.34 / 16.46 |
| confirmed | 44 | 832 | 12174 | 13006 | 66 | 7320 | 10.23 / 15.93 |

## Live Codex comparison

Each retrieval row sums four independent turns of codex-cli 0.180.0 with gpt-6.3-astra at low effort. The ordinary rows sum two turns. Input includes cached input. Uncached is their difference. Output is the provider's output counter. MCP text is a separate tokenizer diagnostic and must never be added to provider input. Exec counts outer tool steps, including tool lookup. Strict requires correct codes, no extra or repeated observed file markers and no tool steps on ordinary tasks. Native commands may read metadata or portions without exposing markers. The marker check measures visible document deliveries.

| Skills | Method | Input | Cached | Uncached | Output | Exec | MCP calls | MCP text | Correct | Strict |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 100 | Codex native | 96409 | 70768 | 25641 | 246 | 3 | 0 | 0 | 4/4 | 4/4 |
| 100 | Indexed control | 130876 | 112320 | 18556 | 377 | 7 | 10 | 659 | 4/4 | 4/4 |
| 100 | Resolve | 119228 | 103469 | 15759 | 337 | 6 | 7 | 761 | 4/4 | 4/4 |
| 100 | Unity profile + auto | 82736 | 67684 | 15052 | 199 | 3 | 3 | 302 | 4/4 | 4/4 |
| 1000 | Codex native | 263309 | 211240 | 52069 | 650 | 9 | 0 | 0 | 4/4 | 4/4 |
| 1000 | Indexed control | 155007 | 128786 | 26221 | 439 | 9 | 11 | 750 | 4/4 | 3/4 |
| 1000 | Resolve | 145281 | 121224 | 24057 | 379 | 8 | 6 | 789 | 4/4 | 4/4 |
| 1000 | Unity profile + auto | 82711 | 67674 | 15037 | 203 | 3 | 3 | 302 | 4/4 | 4/4 |
| 10000 | Codex native | 263569 | 204118 | 59451 | 618 | 9 | 0 | 0 | 4/4 | 4/4 |
| 10000 | Indexed control | 130354 | 112082 | 18272 | 351 | 7 | 8 | 459 | 4/4 | 4/4 |
| 10000 | Resolve | 119205 | 103468 | 15737 | 319 | 6 | 7 | 761 | 4/4 | 4/4 |
| 10000 | Unity profile + auto | 130742 | 112324 | 18418 | 307 | 7 | 5 | 533 | 4/4 | 4/4 |
| 100 test | Inline full library | 77890 | 22272 | 55618 | 50 | 0 | 0 | 0 | 4/4 | inline |
| 100 test | Codex native | 96444 | 70783 | 25661 | 247 | 3 | 0 | 0 | 4/4 | 4/4 |
| 100 test | Indexed control | 130276 | 112048 | 18228 | 363 | 7 | 9 | 386 | 4/4 | 4/4 |
| 100 test | Resolve | 131195 | 112499 | 18696 | 376 | 7 | 7 | 497 | 4/4 | 4/4 |
| 100 test | Resolve + auto | 118639 | 92922 | 25717 | 364 | 6 | 7 | 497 | 4/4 | 4/4 |
| 100 test | Unity profile + auto | 107556 | 81608 | 25948 | 284 | 5 | 5 | 376 | 4/4 | 4/4 |
| 100 ordinary | Empty project | 23235 | 14848 | 8387 | 12 | 0 | 0 | 0 | 2/2 | 2/2 |
| 100 ordinary | Codex native | 27273 | 14848 | 12425 | 12 | 0 | 0 | 0 | 2/2 | 2/2 |
| 100 ordinary | Indexed control | 23283 | 17664 | 5619 | 12 | 0 | 0 | 0 | 2/2 | 2/2 |
| 100 ordinary | Resolve | 23283 | 14848 | 8435 | 12 | 0 | 0 | 0 | 2/2 | 2/2 |
| 100 ordinary | Unity profile + auto | 23327 | 14848 | 8479 | 12 | 0 | 0 | 0 | 2/2 | 2/2 |

### Input relative to native

Negative percentages mean fewer tokens. These samples measure retrieval turns under one configuration. They cannot establish account savings. The new server does not automatically inherit the Codex client's billing cache or retain document receipts on its behalf.

| Skills | Standard input | Standard uncached | Profile input | Profile uncached |
| --- | --- | --- | --- | --- |
| 100 | +23.7% | -38.5% | -14.2% | -41.3% |
| 1000 | -44.8% | -53.8% | -68.6% | -71.1% |
| 10000 | -54.8% | -73.5% | -50.4% | -69.0% |
| 100 test | +36.0% | -27.1% | +11.5% | +1.1% |
| 100 ordinary | -14.6% | -32.1% | -14.5% | -31.8% |

### Strict check exceptions

- 1000 · Indexed control · exact · answer correct True · observed IDs ['unity-sparks', 'unity-sparks']

The validation prompts ask for an exact ID, a French audio skill, multiple Unity skills and an irrelevant fact. The test row uses a different skill, a French Android request, two non-Unity capabilities and a negative. The optional profile includes all Unity-prefixed fixture IDs, including unrequested ones, and enables auto. The extra auto method uses no guide. At 10,000 skills cold indexing can exceed the optional 1.5 s guide window. The profile still enables auto, with preferred IDs omitted when late. The ordinary control only asks for arithmetic and capitalization. It includes a blank project and a native project with 100 skills. Neither the shared on-disk guide nor other plugins were installed.

The native project contains the same files at each size as the corresponding MCP project, with no second registered copy. Codex decides how much metadata to include. Costs need not scale linearly with library size. At 100 skills the independent test also supplies the complete library inline. This synthetic full-load condition gives the model every verification code without a round trip. It differs from both native discovery and the app's estimated full-load baseline.

The controls at each size are retained from the first complete run at that size. The final candidate used the same CLI, model, fixture hash and case indices. The ordinary controls were rerun with the final candidate for shared path tokenization. Account cache state, provider load and nondeterministic decisions are uncontrolled. The trials overlap in time. No selection thresholds were tuned against the test or workload labels. The initialization prompt is a client optimization evaluated on the validation examples. The out-of-profile sample is a small additional check.

### Initialization experiments

The first version gave only the resolve signature. The second showed both signatures at initialization. The final Stdio adapter defers the read signature until an unbudgeted shortlist appears. These comparisons reuse the validation cases and illustrate run-to-run variation.

| Skills | Hint | Method | Exec | Input | Uncached | Strict / 4 |
| --- | --- | --- | --- | --- | --- | --- |
| 100 | Resolve only | Resolve | 8 | 144727 | 26751 | 4 |
| 100 | Resolve only | Unity profile + auto | 3 | 82723 | 17863 | 4 |
| 100 | Both up front | Resolve | 8 | 144395 | 20211 | 4 |
| 100 | Both up front | Unity profile + auto | 5 | 106624 | 18109 | 4 |
| 100 | Staged | Resolve | 6 | 119228 | 15759 | 4 |
| 100 | Staged | Unity profile + auto | 3 | 82736 | 15052 | 4 |
| 1000 | Resolve only | Resolve | 7 | 131753 | 18891 | 4 |
| 1000 | Resolve only | Unity profile + auto | 4 | 94562 | 22576 | 4 |
| 1000 | Both up front | Resolve | 7 | 131466 | 16018 | 4 |
| 1000 | Both up front | Unity profile + auto | 5 | 107277 | 15636 | 4 |
| 1000 | Staged | Resolve | 8 | 145281 | 24057 | 4 |
| 1000 | Staged | Unity profile + auto | 3 | 82711 | 15037 | 4 |

The first 10,000-skill attempt stopped on a resource-list probe while the optional guide waited for a cold index. The partial observations are preserved in [interrupted-10000.json](results/resolution/interrupted-10000.json). The adapter now bounds the wait. The harness counts resource probes and rejects other unexpected tools. The complete comparison includes all four tasks.
