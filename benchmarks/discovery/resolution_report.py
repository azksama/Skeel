"""Regenerate the paired resolution report from portable JSON observations."""

import argparse
import hashlib
import json
from pathlib import Path

HERE = Path(__file__).parent
LABELS = {
    "clean": "Empty project",
    "full": "Inline full library",
    "native": "Codex native",
    "baseline": "Indexed control",
    "skeel": "Resolve",
    "auto": "Resolve + auto",
    "hybrid": "Unity profile + auto",
}


def table(titles, rows):
    return "\n".join(
        "| " + " | ".join(map(str, r)) + " |"
        for r in (titles, ["---"] * len(titles), *rows)
    )


def pair(r):
    return f"{r['median']:.2f} / {r['p95']:.2f}"


def change(value, control):
    return f"{100 * (value / control - 1):+.1f}%"


def tally(rows):
    used = sum(r["usage"]["input_tokens"] for r in rows)
    cached = sum(r["usage"]["cached_input_tokens"] for r in rows)
    return {
        "input": used,
        "cached": cached,
        "uncached": used - cached,
        "output": sum(r["usage"]["output_tokens"] for r in rows),
        "exec": sum(r["exec_calls"] for r in rows),
        "calls": sum(r["mcp"] for r in rows),
        "text": sum(r["mcp_text_tokens"] for r in rows),
        "correct": sum(r["correct"] for r in rows),
        "strict": sum(
            r["correct"] and r.get("exact_reads", True) and r.get("no_tools", True)
            for r in rows
        ),
    }


def render(folder):
    def load(name):
        return json.loads((folder / f"{name}.json").read_bytes())

    perf = {name: load(name) for name in ("reference", "revision")}
    before = perf["reference"]["engine_sha256"]
    after = perf["revision"]["engine_sha256"]
    assert before != after
    assert all(
        perf["reference"][k] == perf["revision"][k]
        for k in ("corpus", "validation_sha256", "test_sha256")
    )
    data = [load(s) for s in ("workload-before", "revision-resolve", "revision-auto")]
    assert [r["engine_sha256"] for r in data] == [before, after, after]
    assert {r["suite"] for r in data} == {
        hashlib.sha256((HERE / "workload.tsv").read_bytes()).hexdigest()
    }
    wrows, timing = [], []
    for n in ("100", "1000", "10000"):
        original = data[0]["sizes"][n]
        total = original["scores"]["input"] + original["scores"]["output"]
        corpus = original["corpus"]
        assert all(r["sizes"][n]["corpus"] == corpus for r in data)
        assert all(r["perf"][n]["corpus"] == corpus for r in perf.values())
        for model in data:
            row = model["sizes"][n]
            assert not model["failures"] and len(row["tasks"]) == 241
            s = row["scores"]
            assert s == {k: sum(t[k] for t in row["tasks"]) for k in s}
            t = s["input"] + s["output"]
            wrows.append(
                [
                    n,
                    model["mode"],
                    s["calls"],
                    s["input"],
                    s["output"],
                    t,
                    change(t, total),
                    s["skill_reads"],
                    s["direct"],
                    s["wrong"],
                    f"{s['top']}/{s['positive']}",
                    f"{s['hits']}/{s['targets']}",
                    f"{s['empty']}/{s['negative']}",
                    pair(row["perf"]),
                ]
            )
        for method, result in perf.items():
            p = result["perf"][n]
            timing.append(
                [
                    n,
                    method,
                    round(p["cold_ms"]),
                    round(p["restart_ms"]),
                    pair(p["exact"]),
                    pair(p["rank"]),
                    pair(p["concurrent"]),
                    p["exact"]["skill_reads"],
                    p["interleaved_baselines"],
                    p["exact"]["cpu_ms"],
                    p["exact"]["max_rss_mib"],
                    round(p["index_bytes"] / 2**20, 2),
                ]
            )
    paired = []
    serial = {probe: load("serial-" + probe) for probe in ("search", "resolve")}
    for n in ("100", "1000", "10000"):
        for probe, run in serial.items():
            assert run["engine_sha256"] == (before if probe == "search" else after)
            assert run["probe"] == probe
            p = run["perf"][n]
            assert p["corpus"] == perf["reference"]["perf"][n]["corpus"]
            assert p["exact"]["skill_reads"] == 1 and p["rank"]["skill_reads"] == 0
            assert p["interleaved_baselines"] == 2 and p["exact"]["n"] == 40
            paired.append(
                [
                    n,
                    probe,
                    round(p["cold_ms"]),
                    round(p["restart_ms"]),
                    pair(p["exact"]),
                    pair(p["rank"]),
                    pair(p["concurrent"]),
                    p["edit_ms"],
                    p["delete_ms"],
                    p["restore_ms"],
                    p["exact"]["skill_reads"],
                ]
            )
    for variant in ["rank-auto", "rank-budget"]:
        scores = load(variant)
        assert scores["engine_sha256"] == after
        assert all(
            scores[k] == perf["revision"][k]
            for k in ("corpus", "validation_sha256", "test_sha256")
        )
    replay = []
    session = load("session-final")
    assert len({r["corpus"] for r in session.values()}) == 1
    for name, r in session.items():
        assert r["engine_sha256"] == (before if name == "before" else after)
        replay.append(
            [
                name,
                r["confirmed"],
                r["input"],
                r["output"],
                r["input"] + r["output"],
                r["main_reads"],
                r["handshake_bytes"],
                pair(r["perf"]),
            ]
        )
    out = [
        "# Skill resolution measurements",
        "Windows, 30 December 2026. [Commands and fixture definitions](README.md#resolution-benchmark) · [Raw JSON](results/resolution) · [Protocol](../../docs/discovery.md#resolve).",
        f"These measurements compare the indexed build in the workspace before this change (`{before}`) and the final resolver (`{after}`). The [older 0.3.1 comparison](RESULTS.md) uses a different control.",
        "## Model-free Stdio workload",
        "Each row covers the same 241 tasks, including 236 positive intents and 32 negative intents. The fixtures include multilingual queries, typos, duplicate titles, combined requests and repeated targets. The control searches once per intent. Resolve groups the intents. The auto arm explicitly sends `auto:true`. A deterministic selector reads only expected files present in returned choices, once per task. The harness checks the full bytes and flags any wrong direct delivery. Recall therefore measures availability to the selector. A human or model may still choose poorly.",
        table(
            [
                "Skills",
                "Mode",
                "Calls",
                "Args",
                "Text",
                "Total",
                "Δ",
                "Reads",
                "Direct",
                "Wrong",
                "Top 1",
                "Recall",
                "Empty negatives",
                "Task ms p50 / p95",
            ],
            wrows,
        ),
        "Args counts serialized tool names and arguments. Text counts all returned blocks including lists, files and manifests. Both use o200k_base. Transport fields and provider context are excluded. The oracle uses the expected labels only after gathering the returned candidates. A nonempty negative represents a suggestion. The wrong column counts incorrect direct deliveries. Counts cover one library size at a time.",
        "## Persistent index with metrics enabled",
        "The established search endpoint runs the exact and ranked probes on the same fixtures, with 20 iterations of each warm probe. Timing covers Stdio including metrics. Cold includes initial indexing. Restart uses a previously populated index. CPU is summed over 20 warm exact calls. RSS is the maximum sampled process working set for those calls. Disk measures the closed index. The final run overlapped other isolated benchmarks. Treat latency differences as descriptive.",
        table(
            [
                "Skills",
                "Build",
                "Cold ms",
                "Restart ms",
                "Exact ms p50 / p95",
                "Rank ms p50 / p95",
                "2 clients ms p50 / p95",
                "Main reads / exact",
                "Baselines for 2 clients",
                "CPU ms",
                "RSS MiB",
                "Disk MiB",
            ],
            timing,
        ),
        "The JSON also records edit, deletion and restoration latency, OS I/O operations and cold CPU. The additional validation and test splits retain their original labels and thresholds.",
        table(
            [
                "Build",
                "Split",
                "Top 1",
                "Recall",
                "Miss",
                "Empty negatives",
                "Wrong direct",
                "Direct",
            ],
            [
                [
                    k,
                    split,
                    *[
                        r[split][metric]
                        for metric in (
                            "top1",
                            "recall",
                            "miss",
                            "negative_empty",
                            "wrong",
                            "direct",
                        )
                    ],
                ]
                for k, r in [
                    *perf.items(),
                    ("auto", load("rank-auto")),
                    ("budget", load("rank-budget")),
                ]
                for split in ("validation", "test")
            ],
        ),
        "### Serial comparison of the two entry points",
        "Both versions were rerun sequentially after the builds and model runs finished. The control calls search. The final binary calls resolve. Both receive identical unfiltered queries. Each cell covers 40 warm probes or six requests for the two-client checks. All durations are in milliseconds. Each edit measurement runs until a lookup observes the new version. Each pair of interleaved discoveries earned exactly two baselines.",
        table(
            [
                "Skills",
                "Tool",
                "Cold",
                "Restart",
                "Exact p50 / p95",
                "Rank p50 / p95",
                "2 clients p50 / p95",
                "Edit",
                "Delete",
                "Restore",
                "Reads / exact",
            ],
            paired,
        ),
        "## Confirmed reuse in a simulated client",
        "Two interleaved editors make 32 calls each for four deliberately long synthetic documents. They rotate context halfway, change one file without changing its length and issue a forced read. The harness compares every delivery with the expected bytes and verifies the previous copy on every hit. Handshake bytes count serialized context and receipt objects separately. File reads include reindexing after the edit. The client keeps receipt metadata outside model context. No Codex session savings are inferred from this replay.",
        table(
            [
                "Mode",
                "Reuse hits",
                "Args",
                "Text",
                "Total",
                "Main reads",
                "Handshake bytes",
                "Call ms p50 / p95",
            ],
            replay,
        ),
    ]
    live = []
    summary = {}
    notes = []
    groups = ["100", "1000", "10000", "holdout", "idle"]
    tags = {"holdout": "100 test", "idle": "100 ordinary"}
    for size in groups:
        r = load("codex-" + size)
        assert r["engine_sha256"] == after and r["neutral"] and r["isolated_tools"]
        assert r.get("split", "validation") == (
            "test" if size == "holdout" else "validation"
        )
        rows = list(r["rows"])
        if not any(t["method"] == "native" for t in rows):
            control = load("control-" + size)
            for k in (
                "cli",
                "model",
                "corpus_sha256",
                "size",
                "ordinary",
                "neutral",
                "isolated_tools",
            ):
                assert r[k] == control[k], k
            assert control.get("split", "validation") == r["split"]
            assert control["baseline_sha256"] == before
            rows += [
                t
                for t in control["rows"]
                if t["method"] in {"native", "full", "baseline"}
            ]
        else:
            assert r["baseline_sha256"] == before
        expected = (
            [0, 1]
            if size == "idle"
            else [0, 12, 23, 25]
            if size == "holdout"
            else [0, 10, 17, 20]
        )
        summary[size] = {}
        for method, label in LABELS.items():
            items = [t for t in rows if t["method"] == method]
            if not items:
                continue
            assert sorted(t["case"] for t in items) == expected
            s = tally(items)
            summary[size][method] = s
            for t in items:
                if not (
                    t["correct"]
                    and t.get("exact_reads", True)
                    and t.get("no_tools", True)
                ):
                    notes.append(
                        f"- {tags.get(size, size)} · {label} · {t['kind']} · answer correct {t['correct']} · observed IDs {t['observed']}"
                    )
            live.append(
                [
                    tags.get(size, size),
                    label,
                    s["input"],
                    s["cached"],
                    s["uncached"],
                    s["output"],
                    s["exec"],
                    s["calls"],
                    s["text"],
                    f"{s['correct']}/{len(items)}",
                    f"{s['strict']}/{len(items)}" if method != "full" else "inline",
                ]
            )
        assert {"native", "baseline", "skeel", "hybrid"} <= summary[size].keys()
        for method in ("skeel", "hybrid", "auto"):
            if method in summary[size]:
                assert summary[size][method]["strict"] == len(expected), (size, method)
        if size == "idle":
            assert "clean" in summary[size]
        if size == "holdout":
            assert {"auto", "full"} <= summary[size].keys()
    out.extend(
        [
            "## Live Codex comparison",
            f"Each retrieval row sums four independent turns of {r['cli']} with {r['model']} at low effort. The ordinary rows sum two turns. Input includes cached input. Uncached is their difference. Output is the provider's output counter. MCP text is a separate tokenizer diagnostic and must never be added to provider input. Exec counts outer tool steps, including tool lookup. Strict requires correct codes, no extra or repeated observed file markers and no tool steps on ordinary tasks. Native commands may read metadata or portions without exposing markers. The marker check measures visible document deliveries.",
            table(
                [
                    "Skills",
                    "Method",
                    "Input",
                    "Cached",
                    "Uncached",
                    "Output",
                    "Exec",
                    "MCP calls",
                    "MCP text",
                    "Correct",
                    "Strict",
                ],
                live,
            ),
            "### Input relative to native",
            "Negative percentages mean fewer tokens. These samples measure retrieval turns under one configuration. They cannot establish account savings. The new server does not automatically inherit the Codex client's billing cache or retain document receipts on its behalf.",
            table(
                [
                    "Skills",
                    "Standard input",
                    "Standard uncached",
                    "Profile input",
                    "Profile uncached",
                ],
                [
                    [
                        tags.get(k, k),
                        *[
                            change(v[m][field], v["native"][field])
                            for m in ("skeel", "hybrid")
                            for field in ("input", "uncached")
                        ],
                    ]
                    for k, v in summary.items()
                ],
            ),
            "### Strict check exceptions",
            "\n".join(notes) or "All required observations passed.",
            "The validation prompts ask for an exact ID, a French audio skill, multiple Unity skills and an irrelevant fact. The test row uses a different skill, a French Android request, two non-Unity capabilities and a negative. The optional profile includes all Unity-prefixed fixture IDs, including unrequested ones, and enables auto. The extra auto method uses no guide. At 10,000 skills cold indexing can exceed the optional 1.5 s guide window. The profile still enables auto, with preferred IDs omitted when late. The ordinary control only asks for arithmetic and capitalization. It includes a blank project and a native project with 100 skills. Neither the shared on-disk guide nor other plugins were installed.",
            "The native project contains the same files at each size as the corresponding MCP project, with no second registered copy. Codex decides how much metadata to include. Costs need not scale linearly with library size. At 100 skills the independent test also supplies the complete library inline. This synthetic full-load condition gives the model every verification code without a round trip. It differs from both native discovery and the app's estimated full-load baseline.",
            "The controls at each size are retained from the first complete run at that size. The final candidate used the same CLI, model, fixture hash and case indices. The ordinary controls were rerun with the final candidate for shared path tokenization. Account cache state, provider load and nondeterministic decisions are uncontrolled. The trials overlap in time. No selection thresholds were tuned against the test or workload labels. The initialization prompt is a client optimization evaluated on the validation examples. The out-of-profile sample is a small additional check.",
        ]
    )
    if (folder / "dual-100.json").exists():
        variants = []
        for n in ("100", "1000"):
            for name, prefix in [
                ("Resolve only", "control-"),
                ("Both up front", "dual-"),
                ("Staged", "codex-"),
            ]:
                r = load(prefix + n)
                assert r["corpus_sha256"] == load("codex-" + n)["corpus_sha256"]
                for method in ("skeel", "hybrid"):
                    trials = [t for t in r["rows"] if t["method"] == method]
                    assert sorted(t["case"] for t in trials) == [0, 10, 17, 20]
                    s = tally(trials)
                    variants.append(
                        [
                            n,
                            name,
                            LABELS[method],
                            s["exec"],
                            s["input"],
                            s["uncached"],
                            s["strict"],
                        ]
                    )
        out.extend(
            [
                "### Initialization experiments",
                "The first version gave only the resolve signature. The second showed both signatures at initialization. The final Stdio adapter defers the read signature until an unbudgeted shortlist appears. These comparisons reuse the validation cases and illustrate run-to-run variation.",
                table(
                    [
                        "Skills",
                        "Hint",
                        "Method",
                        "Exec",
                        "Input",
                        "Uncached",
                        "Strict / 4",
                    ],
                    variants,
                ),
                "The first 10,000-skill attempt stopped on a resource-list probe while the optional guide waited for a cold index. The partial observations are preserved in [interrupted-10000.json](results/resolution/interrupted-10000.json). The adapter now bounds the wait. The harness counts resource probes and rejects other unexpected tools. The complete comparison includes all four tasks.",
            ]
        )
    # Keep the headline numbers derived from the same raw observations as the tables.
    quick = []
    for group in groups:
        v = summary[group]
        quick.append(
            [
                tags.get(group, group),
                v["native"]["input"],
                v["baseline"]["input"],
                v["skeel"]["input"],
                change(v["skeel"]["input"], v["native"]["input"]),
                v["hybrid"]["input"],
                change(v["hybrid"]["input"], v["native"]["input"]),
            ]
        )
    idle = summary["idle"]
    cost = [
        (idle[m]["input"] - idle["clean"]["input"]) / 2 for m in ("skeel", "hybrid")
    ]
    new_trials = sum(
        v[m]["strict"]
        for v in summary.values()
        for m in ("skeel", "auto", "hybrid")
        if m in v
    )
    out[3:3] = [
        "## At a glance",
        "Provider input per group of four retrieval tasks, or two ordinary prompts. The percentages compare each new mode with native Codex. The profile uses Unity preferences plus automatic resolution. Each row represents a small synthetic sample. The separate [live results](#live-codex-comparison) include the cached and uncached counts and the inline baseline.",
        table(
            [
                "Skills",
                "Native",
                "Before",
                "Standard",
                "Δ native",
                "Profile",
                "Δ native",
            ],
            quick,
        ),
        f"All {new_trials} turns using the final binary passed the answer and file-delivery checks. Relative to an empty project the ordinary prompts used {cost[0]:+g} input tokens each in standard mode and {cost[1]:+g} with the profile. The optional profile can help when project IDs fit the task. Recheck outside that domain before enabling it broadly.",
    ]
    return "\n\n".join(out) + "\n", summary


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--data", type=Path, default=HERE / "results" / "resolution")
    parser.add_argument("--output", type=Path, default=HERE / "RESOLUTION.md")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    text, summary = render(args.data)
    if args.check:
        assert args.output.read_text("utf8") == text, "report has drifted"
    else:
        args.output.write_text(text, "utf8", newline="\n")
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
