# Reproduce the discovery benchmark

[Small libraries and off-profile requests](HINTS.md) covers the experimental prompt adapter, per-task input, negative controls and offline verification.

## Resolution benchmark

[Paired results](RESOLUTION.md) · [Raw observations](results/resolution) · [MCP protocol](../../docs/discovery.md#resolve)

This comparison starts from the indexed workspace immediately before adding `resolve`. The control is an intermediate build. Its SHA-256 is recorded in [reference.json](results/resolution/reference.json). A signed 0.3.1 download will not reproduce that control. The underlying source version field is unchanged. For future experiments save a copy of the current executable **before** editing the engine. Binary files in `local/` stay out of source control.

To verify the checked-in observations and rebuild the tables, use Python 3.11 or newer. This step uses no model or external dependencies.

```powershell
$bench = "benchmarks/discovery"
python "$bench/resolution_report.py" --check
```

For a new run, install [requirements.txt](requirements.txt) into the active Python environment and build the app as described below. Keep the saved control separate. Set `SKEEL_INDEXED_CONTROL` to its path when using a different location. These model-free commands only create synthetic skills in temporary directories.

```powershell
$bench = "benchmarks/discovery"
$out = "$bench/local/replay"
$prev = "$bench/local/skeel-indexed-control.exe"
if ($env:SKEEL_INDEXED_CONTROL) { $prev = $env:SKEEL_INDEXED_CONTROL }
$exe = "src-tauri/target/release/skeel.exe"
$env:SKEEL_EXE = (Resolve-Path $exe).Path
$env:PYTHONUTF8 = "1"
python "$bench/test_codex.py"
python "$bench/run.py" $prev "$out/reference.json" --check
python "$bench/workload.py" $prev "$out/workload-before.json" --mode before
python "$bench/run.py" $exe "$out/revision.json" --check
foreach ($mode in "auto","budget") {
  python "$bench/run.py" $exe "$out/rank-$mode.json" --mode $mode --sizes --check
}
foreach ($mode in "resolve","auto") {
  python "$bench/workload.py" $exe "$out/revision-$mode.json" --mode $mode --compare "$out/workload-before.json"
}
python "$bench/session.py" $prev $exe "$out/session-final.json"
python "$bench/run.py" $prev "$out/serial-search.json" --split --probe search --repeat 40
python "$bench/run.py" $exe "$out/serial-resolve.json" --split --probe resolve --repeat 40
```

The [241 labelled tasks](workload.tsv) were frozen before the engine change. Each row has a case type, one or more requests separated by `|`, and the corresponding expected slug sets. A dash means no relevant skill. Selection uses an oracle only for reading returned candidates. The before/after check rejects loss of a required file per intent, fewer first-place hits or empty negatives per task, incorrect direct deliveries, altered bytes or duplicate batch deliveries. Metadata and response costs are separate from provider counters. The [session replay](session.py) simulates a client that can prove an entire file is still in context. Existing clients continue receiving files unless they opt in.

### Optional live model run

These commands consume usage on the authenticated Codex CLI account. They send synthetic tasks and fixture documents to the configured model. Run them only when that is intended. Each run uses disposable projects, a read-only sandbox, isolated tools, the same model and reasoning effort, and neutral MCP prompts that name no specific tools. The Unity profile is generated from every Unity-prefixed identifier in the fixture. The second sample exercises unrelated capabilities with that profile unchanged. Only the inline condition puts all fixture text in the prompt. No native duplicate of a Skeel-managed library is present.

```powershell
$common = @("--isolated-tools","--neutral","--check","--baseline",$prev)
foreach ($size in 100,1000,10000) {
  python "$bench/codex_compare.py" $exe "$out/codex-$size.json" @common --size $size --methods native skeel hybrid
}
python "$bench/codex_compare.py" $exe "$out/codex-idle.json" @common --idle --methods native skeel hybrid
python "$bench/codex_compare.py" $exe "$out/codex-holdout.json" @common --methods native skeel auto hybrid full --split test --cases 0 12 23 25
python "$bench/resolution_report.py" --data $out --output "$out/RESOLUTION.md"
```

A strict failure leaves all observations in JSON. Inspect `observed` for repeated or extra document markers even when the answer is correct. The stored indexed control at 1,000 skills read the requested file twice on the exact task. Its failure is visible in the report. The live harness saves after each observation. Pass `--resume` with the same arguments to complete an interrupted run. It validates the model, library, CLI and executable hashes and preserves existing observations.

The checked-in comparisons reuse control arms across prompt experiments. The script can also generate a report from the combined runs above. Historical files named `control-*` contain the controls alongside a first resolver variant, `dual-*` show the two-signature variant and `codex-*` contain the final measurements. The 10,000-skill control includes the second variant after a cold-start issue interrupted the first. The comparison uses all observations for each listed method. The results are single samples. The counters include system messages, client framing and context replay. Neither the estimates nor the percentages are whole-session savings guarantees.

## Earlier indexed-engine benchmark

[Original results](RESULTS.md) · [Raw measurements](results) · [Architecture](../../docs/discovery.md)

Measurements were taken on Windows 11 build 26200, Ryzen 7 9800X3D, Python 3.13.14, Rust 1.96 and a release build. The control is the published Windows 0.3.1 executable, SHA-256 `cdd83d0e39ff8fd0cced01f655e63878080ded279b784abd96b8a5985498e9ac`. Its source corresponds to [4726d13](https://github.com/azksama/Skeel/commit/4726d13). The checkout at the start of this work was `770d43b`. The two intervening changes were documentation. The source version number remains unchanged. Each result records the executable hash.

The control run started before engine edits. It used the same deterministic fixtures as the indexed runs. The first 10,000-document series overlapped the dependency build. We repeated that entire size with the same control and used the repeat, including its slower concurrent measurement. Windows filesystem caching, background processes and antivirus were not disabled. Repeat on the target machine before setting a latency target.

## Run locally

From the repository root in PowerShell 7, set `SKEEL_CONTROL` to an extracted 0.3.1 `skeel.exe`. Use a separate control binary so a build cannot replace it. The benchmark starts isolated Stdio processes and never uses your installed library. The first tokenizer run may download the public encoding table. Neither skills nor prompts are uploaded by the engine benchmark.

```powershell
$bench = "benchmarks/discovery"
$out = "$bench/local"
$exe = "src-tauri/target/release/skeel.exe"
$env:PYTHONUTF8 = "1"
python -m venv "$bench/.venv"
$py = "$bench/.venv/Scripts/python.exe"
& $py -m pip install -r "$bench/requirements.txt"
Get-FileHash -Algorithm SHA256 $env:SKEEL_CONTROL
& $py "$bench/run.py" $env:SKEEL_CONTROL "$out/before.json"
npm ci
npm run build
cargo build --manifest-path src-tauri/Cargo.toml --release --features tauri/custom-protocol --locked
& $py "$bench/calibrate.py"
& $py "$bench/run.py" $exe "$out/after.json" --check
& $py "$bench/run.py" $exe "$out/auto.json" --mode auto --sizes --check
& $py "$bench/run.py" $exe "$out/budget.json" --mode budget --sizes --check
& $py "$bench/report.py"
```

The `--check` option compares each evaluated split to the recorded control and rejects lost recall, wrong direct answers and automatic loads for ambiguous, typo, negative or multi-target tasks.

With no arguments, `report.py` reproduces the checked-in tables without network access. To render a new run, pass `$out` after collecting the local reports. The live section appears only if `codex.json` exists. The optional CLI comparison is described below. An optional `repeat.json` replaces **all columns** for the listed sizes, after checking the executable and corpus hashes. Generate one with `run.py $env:SKEEL_CONTROL "$out/repeat.json" --sizes 10000 --split`.

### Correctness and regressions

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
npm run build
node node_modules/playwright/cli.js install chromium --only-shell
npm run test:ui
node scripts/check-site.mjs $exe
node scripts/check-tags.mjs $exe
```

The two Node verification scripts at the end use pinned public GitHub files. Pass a local folder of `<slug>/SKILL.md` files after the executable for offline verification. For the 20 public demo queries, each expected slug ranked first and every exact answer was identical to a direct read. The separate tagging check yielded 46/46 correct leading labels and 78/85 accepted labels overall. Both use manually chosen relevance judgments.

## What the tables measure

- [Corpus](corpus.py) builds 100, 1,000 or 10,000 synthetic skills from the catalog, hand-authored short examples and deterministic telemetry distractors. Four have text references. File names and bytes contribute to a SHA-256 fixture identifier. No test points at a real editor installation.
- [Validation](validation.tsv) contains 24 tasks and [test](test.tsv) contains 30. Their positive target slugs are disjoint. Both use the same 100-skill library. The split was fixed before engine work. This is a small, authored evaluation, not a random sample of all workflows. Test results were not used for threshold selection.
- Top 1 is the fraction of positive queries with a relevant first result. Recall counts distinct expected slugs returned, including both choices for an ambiguous title and all parts of a multi-skill task. A miss means zero relevant hits. Negatives require an empty list. Wrong direct loads include choosing a single skill for a multi-target task. On the test split, default mode had 0/3 wrong direct loads and auto had 0/5. This tiny denominator does not establish a general error rate.
- An oracle reads each distinct labelled candidate found once, including both ambiguity alternatives for comparison. A complete direct answer is already the read. The initial control calculated those selected token counts from fixture strings. The [control replay](results/control-quality.json) used actual reads and yielded identical per-task counts. The current runner always issues those reads and checks the original content. This measures retrieval plus a fixed selection policy. A real agent can choose other files.
- The tokenizer counts `{name,arguments}` in minified JSON and the actual response text with `o200k_base`. No wire envelopes, tool definitions or editor context are added. This is a measurement for that tokenizer. The desktop's response-only character estimate and provider-reported session usage are different quantities.
- The first request includes process start and a new index. Restart reopens the existing index in a new process. No OS cache flush was attempted. Warm p95 uses nearest rank over 20 iterations each of an exact query, a ranked query with limit five and a read. The concurrent series uses two processes, three paired requests and reports the six individual latencies. Mutation measurements include waiting for the first correct response. All requests retain metrics writes and file locking. The two-client test checks the actual shared counter after interleaving two searches and two reads.
- CPU is the sum of user and kernel process times with coarse Windows timer resolution. RSS is sampled after responses, not a continuous peak. Closed-index disk usage excludes source files and activity. Open WAL sizes are included separately in the JSON. Process I/O operations from psutil are not document reads. On the 0.3.1 exact path, source inspection gives `3N + 1` main-document reads on the fixture. The new `SKEEL_DIAGNOSTICS=1` counter in response `_meta` measures document and reference reads directly. The runner asserts **one** document per warm exact call, **zero** for ranking and **one** after restart. Diagnostic deltas are process-wide. The benchmark uses separate processes for concurrent samples.
- The three sizes cover scaling of the same Stdio requests. The accuracy panel and live CLI comparison use 100 skills. The larger fixtures intentionally contain many similar distractors. They do not model the size distribution or vocabulary of arbitrary private libraries.

## Encoder choice

The built-in model uses the existing local classifier's topic weights and extra multilingual concept axes. We compared two small quantized ONNX [multilingual E5](https://huggingface.co/Xenova/multilingual-e5-small) and [paraphrase MiniLM](https://huggingface.co/Xenova/paraphrase-multilingual-MiniLM-L12-v2) baselines on validation. The encoder runner pins their revisions, downloads only public artifacts and runs inference locally with two CPU threads. It uses normalized mean pooling, 128 tokens and an exact cosine scan over 100 document vectors. E5 uses query and passage prefixes.

| Dense encoder alone | ONNX bytes | Top 1 | Recall at 5 | Encode 100 docs | Median query |
|---|---:|---:|---:|---:|---:|
| Multilingual E5 small | 118,308,185 | 16/19 | 20/22 | 318.29 ms | 1.44 ms |
| Paraphrase MiniLM L12 v2 | 118,308,126 | 14/19 | 20/22 | 303.45 ms | 1.25 ms |

These are retrieval baselines, not a controlled ablation of the embedding component. They omit the exact resolver, lexical index and MCP accounting. The hybrid system covered 19/19 first results and 22/22 targets on validation, leaving no observed validation misses to justify a second runtime or a neural reranker. The sparse model has a finite vocabulary and can miss new concepts.

```powershell
& $py -m pip install -r "$bench/requirements-encoders.txt"
& $py "$bench/encoders.py" "$out/models"
```

For auto loading we ran [27 combinations](results/calibration.csv) over validation using the production scorer. Identity and ambiguity bypass the gate. The strictest tested score (3.2) and cosine (0.65) retained three semantically resolved cases with zero observed errors at a 0.60 runner-up ratio. Tightening the ratio to 0.45 left two, loosening it to 0.80 allowed four. We kept a 40% margin and required coverage, anchors, and ambiguity checks. A small validation sample is a reason for keeping this mode opt-in.

## Live Codex comparison

This separate command uses the authenticated Codex CLI and sends **synthetic** tasks and retrieved fixture text to the configured model. It consumes account usage. Each case uses a new ephemeral project, a read-only sandbox and no subagents. The benchmark restricts MCP to read-only tools. It does not change editor configuration or copy credentials. Native skills exist only in the native project. The full prompt contains the fixture once. The MCP project has no duplicate native installation of the test skills.

```powershell
& $py "$bench/codex_compare.py" $exe "$out/codex.json" --model gpt-6.3-astra
& $py "$bench/report.py" $out
```

Four fixed validation tasks cover a slug, a French paraphrase, two requested skills and a negative. The file verification codes are derived from document bytes and absent from the exposed metadata. Instructions differ only in how to access each library. The model, reasoning effort and task text stay fixed. For the initial comparison we used a working indexed build, then rechecked all four MCP cases with the final binary. The [replay](results/codex-replay.json) is reported separately. Use `--methods skeel` to repeat just that arm.

The counters are the CLI's actual `turn.completed.usage` values including system context, cached prefixes, tool turns and responses. Do not add search payloads or file sizes again. The results show higher total MCP input and lower uncached input than native on these four tasks. The inline condition finished with fewer turns on these tiny documents. Cache state, app-provided tools and model behavior are not controlled. No general billing or session savings follow from this sample.

### Codex call and idle controls

Use the following commands with the same model on each arm. The offline checks start the built server with a temporary library and measure the standalone hint with `o200k_base`. They never call a model. The live commands consume account usage.

```powershell
$env:SKEEL_EXE = $exe
& $py "$bench/test_codex.py"
& $py "$bench/codex_compare.py" $exe "$out/codex-isolated.json" --methods native skeel --baseline $env:SKEEL_PREVIOUS --isolated-tools --check
& $py "$bench/codex_compare.py" $exe "$out/codex-idle-isolated.json" --methods native skeel --baseline $env:SKEEL_PREVIOUS --isolated-tools --idle --check
& $py "$bench/codex_compare.py" $exe "$out/codex-idle.json" --methods native skeel --baseline $env:SKEEL_PREVIOUS --idle --check
```

Set `SKEEL_PREVIOUS` to a saved copy of the indexed executable before changing the Codex hint. The recorded control is the same executable as [the previous replay](results/codex-replay.json). For a current-only run omit `--baseline $env:SKEEL_PREVIOUS`. The control used the generic read-only message that other clients still receive. That version shared the tool namespace between two short signatures. The current Stdio adapter delays the second signature until Codex needs a choice. The role of the guide is separate. Neither MCP arm installs a native guide in the test project.

- **Isolated** disables Codex apps and plugins for the duration of each CLI process. **Default** leaves those CLI features at their defaults. Both use ephemeral sessions and ignore user configuration. The [default pilot](results/codex-pilot.json) compares the original indexed control with a longer draft hint and native discovery. The [compact replay](results/codex-compact.json) repeats the Skeel arm with the final hint. The [isolated comparison](results/codex-isolated.json) pairs the final binary with the original control and alternates their order. Cache hits, surrounding context and tool decisions can vary.
- **Discovery** explicitly asks the model to find the required skills. Even the negative task can prompt a search. We record completed outer `exec` calls and inner tool calls separately. The order in `steps` is completion order. These counters do not measure model passes directly. `observed` contains fixture slugs identified by verification codes in returned text, including duplicates. Partial reads without a code are invisible to this check. A correct answer and the exact set of full markers are checked separately.
- **Ordinary** asks for arithmetic and capitalization verbatim. Each group uses a fixed working directory and fresh CLI turns. The clean project has neither test library nor Skeel server. The old and new servers use the same synthetic collection, then the native condition adds the 100 skills to the project. `--check` fails if an ordinary turn calls a tool or answers incorrectly. See the [isolated](results/codex-idle-isolated.json) and [default](results/codex-idle.json) observations.
- **Interpretation** counts input once using provider counters. Tool payloads and cached input are subsets. The 17-token read-only hint and the 31-token normal hint are local tokenizer measurements of the instruction string. They exclude the namespace label, the optional guide and client formatting. Ordinary requests added 24 input tokens versus the clean control in isolation, unchanged from the previous server. With CLI defaults, the two observed differences were +4 tokens each versus the previous server. These small samples do not establish a fixed cost for every model, environment or session.
