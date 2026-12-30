"""Black-box MCP benchmark, Python 3.11+, psutil and tiktoken."""

import argparse
import hashlib
import json
import math
import os
import platform
import statistics
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path

import psutil
import tiktoken
from corpus import HERE, library, populate, tasks

ENC = tiktoken.get_encoding("o200k_base")


def tokens(text):
    return len(ENC.encode_ordinary(text))


def encode(obj):
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":"))


class Client:
    def __init__(self, exe, home, label):
        self.home = home
        self.label = label
        self.proc = subprocess.Popen(
            [exe, "--mcp-stdio"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            cwd=home,
            env={
                **os.environ,
                "SKEEL_HOME": str(home),
                "SKEEL_DIAGNOSTICS": "1",
                "SKEEL_PROJECT": "",
                "SKEEL_MODEL": "",
                "SKEEL_READ_ONLY": "1",
                "SKEEL_AUTO_RESOLVE": "0",
            },
        )
        self.ps = psutil.Process(self.proc.pid)
        self.n = 0

    def request(self, name, args, **extra):
        self.n += 1
        params = {
            "name": name,
            "arguments": args,
            "_meta": {"skeel.azks.fr/session": self.label, **extra},
        }
        wire = encode(
            {"jsonrpc": "2.0", "id": self.n, "method": "tools/call", "params": params}
        )
        count = self.ps.io_counters().read_count
        cpu = sum(self.ps.cpu_times()[:2])
        start = time.perf_counter_ns()
        self.proc.stdin.write(wire.encode() + b"\n")
        self.proc.stdin.flush()
        data = self.proc.stdout.readline()
        ms = (time.perf_counter_ns() - start) / 1e6
        read = self.ps.io_counters().read_count - count
        used = sum(self.ps.cpu_times()[:2]) - cpu
        msg = json.loads(data)
        assert msg["id"] == self.n and not msg["result"]["isError"], msg
        result = msg["result"]
        self.parts = [p["text"] for p in result["content"]]
        self.metadata = result.get("_meta", {})
        text = self.parts[0]
        stats = {
            "ms": round(ms, 3),
            "cpu_ms": round(used * 1e3, 3),
            "ops": read,
            "rss_mib": round(self.ps.memory_info().rss / 2**20, 2),
            "input": tokens(encode({"name": name, "arguments": args})),
            "output": sum(map(tokens, self.parts)),
        }
        if "_meta" in result and "skillReads" in result["_meta"]:
            stats["skill_reads"] = result["_meta"]["skillReads"]
        return text, stats

    def close(self):
        self.proc.stdin.close()
        try:
            assert self.proc.wait(timeout=20) == 0
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()
            raise


@contextmanager
def client(exe, home, label="editor-a"):
    process = Client(exe, home, label)
    try:
        yield process
    finally:
        process.close()


def summary(rows):
    times = sorted(r["ms"] for r in rows)
    return dict(
        n=len(times),
        median=round(statistics.median(times), 3),
        p95=times[math.ceil(0.95 * len(times)) - 1],
        cpu_ms=round(sum(r["cpu_ms"] for r in rows), 2),
        max_rss_mib=max(r["rss_mib"] for r in rows),
        **{
            k: round(statistics.mean(r[k] for r in rows), 2)
            for k in ("ops", "input", "output", "skill_reads")
            if k in rows[0]
        },
    )


def footprint(home):
    return sum(
        p.stat().st_size
        for p in home.iterdir()
        if p.is_file() and "metrics" not in p.name
    )


def perf(exe, home, docs, repeats, probe="legacy"):
    tool = "resolve" if probe == "resolve" else "search"
    target = "unity-sparks"
    exact = {"query": target}
    general = {"query": "Unity particle effects"}
    if probe == "legacy":
        general["limit"] = 5
    output = {}
    start = time.perf_counter()
    with client(exe, home) as c:
        data, stats = c.request(tool, exact)
        assert data == docs[target]
        output["cold_ms"] = round((time.perf_counter() - start) * 1000, 3)
        output["cold"] = stats
        for key, name, args in [
            ("exact", tool, exact),
            ("rank", tool, general),
            ("read", "read", {"skill": target}),
        ]:
            samples = []
            for _ in range(repeats):
                data, stats = c.request(name, args)
                if key == "rank":
                    assert json.loads(data)[0]["slug"] == target, data[:240]
                else:
                    assert data == docs[target]
                samples.append(stats)
            if "skill_reads" in samples[0]:
                expected = 0 if key == "rank" else 1
                assert all(sample["skill_reads"] == expected for sample in samples), (
                    key,
                    samples,
                )
            output[key] = summary(samples)
            print(len(docs), key, output[key], flush=True)
        other = home / "skills" / "swift-screen" / "SKILL.md"
        original = other.read_bytes()
        for change in ("edit", "delete", "restore"):
            if change == "edit":
                other.write_bytes(original.replace(b"Swift layouts", b"Quartz revamp"))
            elif change == "delete":
                other.unlink()
            else:
                other.write_bytes(original)
            deadline = time.monotonic() + 120
            start = time.monotonic()
            while True:
                val, _ = c.request(
                    tool,
                    {
                        "query": "Swift layouts"
                        if change == "restore"
                        else "Quartz revamp"
                    },
                )
                if (
                    val == original.decode()
                    if change == "restore"
                    else val
                    == original.decode().replace("Swift layouts", "Quartz revamp")
                    if change == "edit"
                    else val.startswith("No match")
                    or not any(x["slug"] == "swift-screen" for x in json.loads(val))
                ):
                    break
                assert time.monotonic() < deadline, change
                time.sleep(0.025)
            output[change + "_ms"] = round(1000 * (time.monotonic() - start), 3)
        with client(exe, home, "editor-b") as b, ThreadPoolExecutor(2) as pool:
            b.request(tool, exact)
            results = []
            for _ in range(3):
                jobs = [pool.submit(p.request, tool, exact) for p in (c, b)]
                for job in jobs:
                    data, stats = job.result()
                    assert data == docs[target]
                    results.append(stats)
            output["concurrent"] = summary(results)
            before = json.loads((home / "metrics.json").read_bytes())
            for proc in (c, b):
                proc.request(tool, general)
            for proc in (c, b):
                proc.request("read", {"skill": target})
            m = json.loads((home / "metrics.json").read_bytes())
            output["interleaved_baselines"] = round(
                (m["baselineTokens"] - before["baselineTokens"])
                / m["storeFullLoadTokens"],
                3,
            )
            assert m["totalCalls"] == c.n + b.n
        if "skill_reads" in output["cold"]:
            assert output["interleaved_baselines"] == 2
        output["index_bytes_open"] = footprint(home)
    output["index_bytes"] = footprint(home)
    start = time.monotonic()
    with client(exe, home) as reopened:
        text, stats = reopened.request(tool, exact)
        assert text == docs[target]
        if "skill_reads" in stats:
            assert stats["skill_reads"] == 1, stats
            output["restart_skill_reads"] = stats["skill_reads"]
        output["restart_ms"] = round(1000 * (time.monotonic() - start), 3)
    return output


def quality(exe, home, docs, split, opts):
    rows = []
    reverse = {v: k for k, v in docs.items()}
    with client(exe, home) as c:
        for i, (kind, query, expected) in enumerate(tasks(split)):
            raw, measure = c.request("search", {"query": query, **opts})
            loaded = reverse.get(raw)
            hits = [loaded] if loaded else [r["slug"] for r in json.loads(raw)]
            assert len(hits) == len(set(hits))
            relevant = set(expected) & set(hits)
            # Fixed oracle policy: request every distinct labelled match
            # returned, once. Never fetch the direct document a second time.
            read = extra = 0
            if loaded:
                read = measure["output"]
            else:
                for slug in sorted(relevant):
                    doc, cost = c.request("read", {"skill": slug})
                    assert doc == docs[slug], f"changed instructions for {slug}"
                    read += cost["output"]
                    extra += cost["input"]
            rows.append(
                {
                    "i": i,
                    "kind": kind,
                    "first": hits[0] if hits else None,
                    "hit": bool(hits and hits[0] in expected),
                    "needed": len(expected),
                    "found": len(relevant),
                    "returned": len(hits),
                    "direct": bool(loaded),
                    "wrong": bool(
                        loaded and (len(expected) != 1 or loaded not in expected)
                    ),
                    "query": measure["input"],
                    "results": 0 if loaded else measure["output"],
                    "files": read,
                    "extra_input": extra,
                }
            )
    pos = [r for r in rows if r["needed"]]
    neg = [r for r in rows if not r["needed"]]
    return {
        "top1": sum(r["hit"] for r in pos) / len(pos),
        "recall": sum(r["found"] for r in pos) / sum(r["needed"] for r in pos),
        "miss": sum(not r["found"] for r in pos) / len(pos),
        "negative_empty": sum(not r["returned"] for r in neg) / len(neg),
        **{
            k: sum(r[k] for r in rows)
            for k in ("wrong", "direct", "query", "results", "extra_input", "files")
        },
        "samples": rows,
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--sizes", type=int, nargs="*", default=[100, 1000, 10000])
    parser.add_argument("--repeat", type=int, default=20)
    parser.add_argument(
        "--probe",
        choices=["legacy", "search", "resolve"],
        default="legacy",
        help="Performance probes only. Search and resolve use identical unfiltered arguments.",
    )
    parser.add_argument(
        "--split",
        nargs="*",
        choices=["validation", "test"],
        default=["validation", "test"],
    )
    parser.add_argument(
        "--mode", choices=["default", "budget", "auto"], default="default"
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Reject retrieval regressions against the recorded control",
    )
    args = parser.parse_args()
    exe = args.binary.resolve(strict=True)
    opts = {"default": {}, "auto": {"auto": True}, "budget": {"budget": 100}}[args.mode]
    if args.repeat < 1 or any(n < 100 for n in args.sizes):
        parser.error("Use a positive sample count and at least 100 skills per fixture")
    report = {
        "engine_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
        "os": platform.platform(),
        "cpu": platform.processor(),
        "tokenizer": "o200k_base",
        "mode": args.mode,
        "probe": args.probe,
        "perf": {},
    }

    def save():
        args.output.parent.mkdir(exist_ok=True, parents=True)
        args.output.write_text(json.dumps(report, indent=2) + "\n", "utf8")

    for split in args.split:
        docs = library(100)
        with tempfile.TemporaryDirectory(prefix="skeel-eval-") as home:
            report["corpus"] = populate(Path(home) / "skills", docs)
            report["full"] = sum(map(tokens, docs.values()))
            report[split + "_sha256"] = hashlib.sha256(
                (HERE / (split + ".tsv")).read_bytes()
            ).hexdigest()
            report[split] = quality(exe, Path(home), docs, split, opts)
            save()
            if args.check:
                reference = json.loads(
                    (HERE / "results" / "before.json").read_text("utf8")
                )
                assert reference["corpus"] == report["corpus"]
                assert reference[split + "_sha256"] == report[split + "_sha256"]
                for key in ["top1", "recall", "negative_empty"]:
                    assert report[split][key] >= reference[split][key], (split, key)
                assert report[split]["miss"] <= reference[split]["miss"]
                assert not report[split]["wrong"], (split, "incorrect direct answer")
                for row, control in zip(
                    report[split]["samples"], reference[split]["samples"], strict=True
                ):
                    assert row["found"] >= control["found"], (
                        split,
                        row["i"],
                        "lost relevant documents",
                    )
                    if row["kind"] in {"ambiguity", "multi", "negative", "typo"}:
                        assert not row["direct"], (split, row["i"], "should abstain")
            print(split, "recorded", flush=True)
    for n in args.sizes:
        docs = library(n)
        with tempfile.TemporaryDirectory(prefix="skeel-bench-") as home:
            digest = populate(Path(home) / "skills", docs)
            report["perf"][str(n)] = {
                "corpus": digest,
                **perf(exe, Path(home), docs, args.repeat, args.probe),
            }
            save()


if __name__ == "__main__":
    main()
