"""Verify matching inputs and emit the comparison tables from measured JSON."""

import argparse
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent


def codex_calls(directory):
    """Report each environment separately, retaining the initial larger hint."""

    def read(name):
        return json.loads((directory / f"codex-{name}.json").read_bytes())

    isolated = read("isolated")
    methods = ["native", "baseline", "skeel"]
    print("\n## Codex tool calls\n")
    print(
        "Provider input includes cached input. The MCP column counts tokens in returned text with o200k_base and is already represented in input. An outer Codex exec can group several inner calls. [Protocol and limitations](README.md#codex-call-and-idle-controls).\n"
    )
    print(
        "| Environment | Method | Correct | Exact file sets | exec | MCP text | Input | Cached | Uncached | Output |"
    )
    print("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|")
    names = {"native": "Native", "baseline": "Skeel before", "skeel": "Skeel direct"}

    def group(data, name):
        for k in ["cli", "model", "corpus_sha256", "full_tokens"]:
            assert data[k] == isolated[k], k
        if "baseline_sha256" in data:
            assert data["baseline_sha256"] == isolated["baseline_sha256"]
        if data.get("isolated_tools", False) != (name == "Isolated"):
            raise ValueError("Mismatched Codex tools")

    def active(data, env, methods, pilot=False):
        group(data, env)
        if not pilot:
            assert data["engine_sha256"] == isolated["engine_sha256"]
        for m in methods:
            rows = [r for r in data["rows"] if r["method"] == m]
            assert sorted(r["case"] for r in rows) == [0, 10, 17, 20]
            label = "Skeel long hint" if pilot and m == "skeel" else names[m]
            total, cached, out = [
                sum(r["usage"][key] for r in rows)
                for key in ["input_tokens", "cached_input_tokens", "output_tokens"]
            ]
            correct, exact, calls, payload = [
                sum(r[key] for r in rows)
                for key in ["correct", "exact_reads", "exec_calls", "mcp_text_tokens"]
            ]
            print(
                f"| {env} | {label} | {correct}/4 | {exact}/4 | {calls} | {payload:,} | {total:,} | {cached:,} | {total - cached:,} | {out:,} |"
            )

    active(isolated, "Isolated", methods)
    if (directory / "codex-pilot.json").exists():
        active(read("pilot"), "Default", methods, pilot=True)
        active(read("compact"), "Default", ["skeel"])
    print("\n### Ordinary tasks with no retrieval instruction\n")
    print(
        "Each row compares the same working directory and task across four fresh turns. Delta is direct minus before. Clean omits Skeel and the test skills. Native includes 100 local skills.\n"
    )
    print(
        "| Environment | Task | Clean input | Native input | Skeel before | Skeel direct | Delta | Correct | No tool calls |"
    )
    print("|---|---|---:|---:|---:|---:|---:|---:|---:|")
    for env, file in [("Isolated", "idle-isolated"), ("Default", "idle")]:
        if not (directory / f"codex-{file}.json").exists():
            continue
        data = read(file)
        group(data, env)
        assert data["ordinary"] and data["engine_sha256"] == isolated["engine_sha256"]
        for i in [0, 1]:
            rows = [r for r in data["rows"] if r["case"] == i]
            assert len(rows) == 4 and len({r["prompt_tokens"] for r in rows}) == 1
            by_method = {r["method"]: r["usage"]["input_tokens"] for r in rows}
            clean, native, old, new = [by_method[m] for m in ["clean", *methods]]
            print(
                f"| {env} | {rows[0]['kind']} | {clean:,} | {native:,} | {old:,} | {new:,} | {new - old:+,} | {sum(r['correct'] for r in rows)}/4 | {sum(r['no_tools'] for r in rows)}/4 |"
            )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path, nargs="?", default=HERE / "results")
    args = parser.parse_args()

    def load(name):
        return json.loads((args.directory / f"{name}.json").read_text("utf8"))

    before = load("before")
    after = load("after")
    auto = load("auto")
    budget = load("budget")
    engines = [
        ("0.3.1", before),
        ("Indexed", after),
        ("Auto", auto),
        ("Budget 100", budget),
    ]
    for label, report in engines:
        for key in ["corpus", "validation_sha256", "test_sha256", "full", "tokenizer"]:
            assert report[key] == before[key], (label, key)
        if label != "0.3.1":
            assert report["engine_sha256"] == after["engine_sha256"]
    assert before["perf"].keys() == after["perf"].keys()
    repeat = args.directory / "repeat.json"
    baseline = before["perf"].copy()
    print("# Discovery results\n")
    print(
        "The [method and limits](README.md) apply to all tables. Durations are milliseconds. Each warm cell shows median / p95.\n"
    )
    if repeat.exists():
        replay = load("repeat")
        assert replay["engine_sha256"] == before["engine_sha256"]
        for n, r in replay["perf"].items():
            assert r["corpus"] == baseline[n]["corpus"]
            print(
                f"The {int(n):,}-skill control was repeated after the initial build overlapped timing. The original exact median was {baseline[n]['exact']['median']:,.2f} ms. All control columns for this size use the repeat.\n"
            )
            baseline[n] = r
    print("## Stdio latency with metrics enabled\n")
    print(
        "| Skills | Engine | First request | Restart | Exact | Ranked | Read | Two clients |"
    )
    print("|---:|---|---:|---:|---:|---:|---:|---:|")
    rows = []
    for n, control in baseline.items():
        result = after["perf"][n]
        assert control["corpus"] == result["corpus"]
        for label, data in [("0.3.1", control), ("Indexed", result)]:
            rows.append((int(n), label, data))
            cells = []
            for key in ["exact", "rank", "read", "concurrent"]:
                assert control[key]["n"] == result[key]["n"]
                cells.append(f"{data[key]['median']:,.2f} / {data[key]['p95']:,.2f}")
            print(
                f"| {int(n):,} | {label} | {data['cold_ms']:,.2f} | {data['restart_ms']:,.2f} | "
                + " | ".join(cells)
                + " |"
            )
    print("\n## Update visibility and resource use\n")
    print(
        "Edit, delete and restore measure the first correct response after the file operation. CPU is process time per warm exact call, RSS is the largest sample for that series and disk is the closed index. Read operations include all process I/O. Baselines count equivalent full loads for two interleaved discoveries.\n"
    )
    print(
        "| Skills | Engine | Edit | Delete | Restore | CPU ms | RSS MiB | Disk MiB | Read ops | Baselines |"
    )
    print("|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|")
    for n, label, r in rows:
        x = r["exact"]
        print(
            f"| {n:,} | {label} | {r['edit_ms']:,.2f} | {r['delete_ms']:,.2f} | {r['restore_ms']:,.2f} | {x['cpu_ms'] / x['n']:.2f} | {x['max_rss_mib']:.2f} | {r['index_bytes'] / 2**20:.2f} | {x['ops']:,.1f} | {r['interleaved_baselines']:.0f} |"
        )
    for split in ("validation", "test"):
        samples = before[split]["samples"]
        pos = sum(bool(s["needed"]) for s in samples)
        needed = sum(s["needed"] for s in samples)
        neg = len(samples) - pos
        print(
            f"\n## {split.title()} · {pos} positive, {neg} negative, {needed} relevant documents\n"
        )
        print(
            "| Mode | Top 1 | Recall | Miss | Empty on negatives | Direct | Wrong direct |"
        )
        print("|---|---:|---:|---:|---:|---:|---:|")
        for label, report in engines:
            q = report[split]
            assert len(q["samples"]) == len(samples)
            assert all(
                (s["kind"], s["needed"]) == (c["kind"], c["needed"])
                for s, c in zip(q["samples"], samples)
            )
            print(
                f"| {label} | {q['top1']:.1%} | {q['recall']:.1%} | {q['miss']:.1%} | {q['negative_empty']:.1%} | {q['direct']} | {q['wrong']} |"
            )
        print(
            f"\nOne copy of every main document is {before['full']:,} o200k_base tokens. Repeating that for all {len(samples)} tasks would supply {len(samples) * before['full']:,} document tokens. Each actual selected file counts once per task, including direct answers.\n"
        )
        print("| Mode | Search input | Lists | Read input | Files | Total |")
        print("|---|---:|---:|---:|---:|---:|")
        for label, report in engines:
            q = report[split]
            counts = [q[key] for key in ("query", "results", "extra_input", "files")]
            print(
                f"| {label} | "
                + " | ".join(f"{n:,}" for n in counts + [sum(counts)])
                + " |"
            )
    if not (args.directory / "codex.json").exists():
        return
    codex = load("codex")
    print(f"\n## Live {codex['cli']} · {codex['model']}\n")
    print(
        "Provider counters for complete turns. Cached input is a subset of input. The rows below do not add the skill payloads from the previous tables.\n"
    )
    print("| Mode | Correct | Input | Cached input | Input excluding cached | Output |")
    print("|---|---:|---:|---:|---:|---:|")
    expected = sorted(r["case"] for r in codex["rows"] if r["method"] == "native")
    assert expected and len(set(expected)) == len(expected)

    def live(name, method, report):
        assert report["model"] == codex["model"] and report["cli"] == codex["cli"]
        subset = [r for r in report["rows"] if r["method"] == method]
        assert sorted(r["case"] for r in subset) == expected
        total, cached, out = [
            sum(r["usage"][key] for r in subset)
            for key in ["input_tokens", "cached_input_tokens", "output_tokens"]
        ]
        print(
            f"| {name} | {sum(r['correct'] for r in subset)}/{len(subset)} | {total:,} | {cached:,} | {total - cached:,} | {out:,} |"
        )

    for method in ["full", "native", "skeel"]:
        live(method.title(), method, codex)
    if (args.directory / "codex-replay.json").exists():
        replay = load("codex-replay")
        assert replay["engine_sha256"] == after["engine_sha256"]
        live("Skeel replay", "skeel", replay)
    print(
        "\nThe replay is a separate observation. Cache state, tool choices and turn length vary. These figures do not establish an end-to-end percentage saving."
    )
    if (args.directory / "codex-isolated.json").exists():
        codex_calls(args.directory)


if __name__ == "__main__":
    main()
