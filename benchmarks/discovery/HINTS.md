# Small libraries and off-profile discovery

[Setup and privacy](../../docs/discovery.md#experimental-codex-prompt-hints) · [Raw observations](results/hints) · [Previous resolver](RESOLUTION.md)

## What changes

An optional local command looks for a small number of unambiguous candidates before Codex chooses tools. It consults the existing index without a project preference. The model can ask for the relevant IDs together, avoiding an extra round of discovery and its repeated input. When the evidence is weak, it leaves discovery alone.

The following experiment uses real Codex CLI turns on synthetic projects. It **replays** the local command's exact output through an ephemeral developer instruction when nonempty. The hook was never registered or trusted on this machine. A user-approved live hook may have different framing, timing and caching. Its end-to-end behavior remains unverified.

## Off-profile sample

Windows, 30 December 2026. Codex CLI 0.180.0, gpt-6.3-astra, low effort, isolated tools. The same [four test cases](test.tsv) were run once per method at each size. Cases 0, 12 and 23 require one exact Swift skill, a French Android startup query and two files for voice and photo cleanup. Case 25 asks the model to check for a skill on a simple arithmetic task. The Unity profile has the same preferred IDs and automatic resolution settings throughout. The neutral Skeel prompt specifies the library source without naming a tool. The native arm uses only the project's native skills. Each required file has a verification marker.

All counts are provider tokens. Positive and negative input add up to total input. Uncached input is a subset of total input. Steps count outer tool executions, including shells on the native arm. Each method returned all required verification codes and read the expected files exactly once, with no extra reads visible in the tool results. The four test cases per method are a small sample. Repeated runs can change the number of steps.

| Skills | Method | Positive input | Negative input | Total input | Uncached | Output | Steps |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 20 | Codex native | 73113 | 12084 | 85197 | 26656 | 252 | 3 |
| 20 | Skeel | 94954 | 23511 | 118465 | 18180 | 310 | 6 |
| 20 | Skeel + hint | 71252 | 23513 | 94765 | 18125 | 267 | 4 |
| 20 | Unity profile | 95809 | 11730 | 107539 | 18509 | 272 | 5 |
| 20 | Unity profile + hint | 71247 | 23541 | 94788 | 18076 | 243 | 4 |
| 100 | Codex native | 82739 | 13705 | 96444 | 25661 | 254 | 3 |
| 100 | Skeel | 95140 | 23501 | 118641 | 15455 | 326 | 6 |
| 100 | Skeel + hint | 71141 | 23507 | 94648 | 22618 | 259 | 4 |
| 100 | Unity profile | 95266 | 11726 | 106992 | 18243 | 291 | 5 |
| 100 | Unity profile + hint | 71244 | 23552 | 94796 | 18088 | 259 | 4 |

* Compared with standard Skeel, neutral hints reduced total input by 20.0% at 20 skills and 20.2% at 100. With a Unity profile active, the reductions were 11.9% and 11.4%.
* For the three positive tasks alone, hints used 2.5% less input than native at 20 and 14.0% less at 100. With the negative case included the differences were **11.2% more** and **1.9% less** respectively. The exact case alone cost 75 and 68 more tokens than standard Skeel. Both already took one step.
* On the negative task the adapter supplied no context. Codex still checked MCP in both hint arms. It skipped tools in both native and both profile-only trials. Charging the full extra round to the adapter would confound ordinary model variability with a hint that never appeared.
* Cache hits changed between turns. At 100 skills, neutral hints used **more** uncached input than standard Skeel despite requiring fewer total tokens. No cost or general session savings follow from this sample.

### Ordinary requests and validation

The two [ordinary prompts](codex_compare.py) for arithmetic and capitalization contain no discovery instruction. All six responses were correct without a tool call. Neither hinted turn emitted context. Input across the pair was 23227 tokens with no library, 23275 with standard Skeel and 23275 with hints. Registering MCP cost 24 tokens per prompt in this setup. Running the local command still has a latency cost.

The [separate four Unity validation turns](results/hints/unity100.json) used 94675 input tokens, 18027 uncached and 250 output. All four passed the same strict answer and delivery checks. The [earlier Unity profile](RESOLUTION.md) already used 82736 input tokens on that set. A working profile can be cheaper for recurring in-domain requests. These two observations come from distinct runs.

## Local suggestion coverage

The final binary processed raw synthetic inputs through the real command, separately from model trials. Validation, test and workload are separate samples. The workload combines independent intents with “and”. A task requiring an absent skill is excluded at 20 skills. The corpus at 20 is a subset of the 100-skill corpus. Do not pool the two as independent replications. The 100-skill workload contains 241 **tasks** and the standard MCP test reports 268 individual **intents**.

| Skills | Split | Tasks | Positive tasks | Exact suggestions | Abstentions | Extra IDs | Median ms | p95 ms |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 20 | validation | 18 | 13 | 7 | 11 | 0 | 13.52 | 14.929 |
| 20 | test | 28 | 22 | 9 | 19 | 0 | 13.74 | 14.536 |
| 20 | workload | 136 | 106 | 78 | 58 | 0 | 13.8 | 15.292 |
| 100 | validation | 24 | 19 | 7 | 17 | 0 | 14.05 | 15.663 |
| 100 | test | 30 | 24 | 9 | 21 | 0 | 13.98 | 15.741 |
| 100 | workload | 241 | 211 | 149 | 92 | 0 | 13.95 | 15.699 |

Every nonempty suggestion matched the full expected set in these fixtures. No negative task produced a suggestion. The remaining positive tasks still depend on normal MCP retrieval. These are candidate decisions, not measurements of model recall. Timings include process startup with a warm local index, using nearest-rank p95. The test checks that an absent index is left absent and that the metrics file stays byte-identical across probes.

### Build provenance

The comparison uses control `de053b9c2ce93640e5b108b3124edc4badac234e14ec34a03002451dfad02e1b` and the initial replay build `55f744fce6473f66e28329c3a5992b8e5bba6d032f8a74650dec7e290c415ae5`. The [final offline build](results/hints/evidence.json) adds per-clause checks and removes duplicate evidence from multiword concepts after adversarial unit tests. It was checked locally against all 22 [context digests](results/hints/contexts.json) from the replay build. All matched, including empty payloads. Provider counts above belong to the initial replay trials. The standard resolver and confidence thresholds are unchanged.

## Reproduce

Use the [build and Python setup](README.md#run-locally). Run these commands from the repository root with the Python environment activated. The first group makes no model calls.

```powershell
$bench = "benchmarks/discovery"
$out = "$bench/local/hints"
$exe = "src-tauri/target/release/skeel.exe"
$env:SKEEL_EXE = (Resolve-Path $exe).Path
python "$bench/test_codex.py"
python "$bench/hint_report.py" --binary $exe
python "$bench/prompt_hints.py" $exe "$out/evidence.json" --sizes 20 100
python "$bench/workload.py" $exe "$out/auto.json" --mode auto --sizes 100 --compare "$bench/results/resolution/revision-auto.json"
```

The optional commands below use the authenticated Codex CLI and consume account usage. They send synthetic fixtures and questions to the model. The same current binary can exercise both conditions because the adapter only runs when invoked separately. To use an archived standard build, set `$control` to its path. No approval or configuration is persisted.

```powershell
$control = $exe
$common = @("--neutral", "--isolated-tools", "--check")
foreach ($n in 20,100) {
  python "$bench/codex_compare.py" $control "$out/control$n.json" @common --size $n --methods native skeel hybrid --split test --cases 0 12 23 25
  python "$bench/codex_compare.py" $exe "$out/hints$n.json" @common --size $n --methods hint hint-profile --split test --cases 0 12 23 25
}
python "$bench/codex_compare.py" $exe "$out/unity100.json" @common --size 100 --methods hint
python "$bench/codex_compare.py" $exe "$out/idle.json" @common --size 100 --methods skeel hint --idle
```
