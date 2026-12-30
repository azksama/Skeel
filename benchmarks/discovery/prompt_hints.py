"""Synthetic UserPromptSubmit inputs only. Never edit Codex configuration."""

import argparse
import hashlib
import json
import math
import os
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

from corpus import library, populate, tasks
from run import client, tokens
from workload import cases


def prepare(exe, home):
    with client(exe, home) as c:
        c.request("search", {"query": "", "limit": 1})


def hint(exe, home, prompt):
    start = time.monotonic()
    run = subprocess.run(
        [exe, "--codex-hint"],
        cwd=home,
        env={**os.environ, "SKEEL_HOME": str(home)},
        input=json.dumps(
            {"hook_event_name": "UserPromptSubmit", "prompt": prompt}
        ).encode(),
        capture_output=True,
        timeout=3,
        check=True,
    )
    elapsed = round(1000 * (time.monotonic() - start), 3)
    assert not run.stderr
    event = json.loads(run.stdout)
    result = event.get("hookSpecificOutput", {})
    assert not event or (
        list(event) == ["hookSpecificOutput"]
        and result["hookEventName"] == "UserPromptSubmit"
    )
    text = result.get("additionalContext", "")
    ids = json.loads(text[text.index("[") : text.index("]") + 1]) if text else []
    assert len(set(ids)) == len(ids) <= 3 and all(
        (home / "skills" / i / "SKILL.md").is_file() for i in ids
    )
    assert tokens(text) <= 165
    return text, {"ids": ids, "ms": elapsed, "tokens": tokens(text)}


def run_suite(exe, size, split):
    docs = library(size)
    if split == "workload":
        samples = [
            (kind, " and ".join(queries), set.union(*expected))
            for kind, queries, expected in cases()
        ]
    else:
        samples = [(kind, q, set(ids)) for kind, q, ids in tasks(split)]
    measured = []
    with tempfile.TemporaryDirectory(prefix="skeel-hints-") as root:
        home = Path(root)
        corpus = populate(home / "skills", docs)
        assert not hint(exe, home, "Unity audio mixer levels")[0]
        assert not (home / "search-v1.sqlite3").exists()
        prepare(exe, home)
        metrics = (home / "metrics.json").read_bytes()
        for i, (kind, query, expected) in enumerate(samples):
            if not expected.issubset(docs):
                continue
            _, stats = hint(exe, home, query)
            found = set(stats["ids"])
            measured.append(
                dict(
                    i=i,
                    kind=kind,
                    expected=sorted(expected),
                    extra=sorted(found - expected),
                    **stats,
                )
            )
        assert (home / "metrics.json").read_bytes() == metrics
    times = sorted(r["ms"] for r in measured)
    offered = [r for r in measured if r["ids"]]
    return {
        "corpus": corpus,
        "tasks": len(measured),
        "positive": sum(bool(r["expected"]) for r in measured),
        "offered": len(offered),
        "correct_exact": sum(sorted(r["ids"]) == r["expected"] for r in offered),
        "extra": sum(bool(r["extra"]) for r in measured),
        "negative_hints": sum(not r["expected"] for r in offered),
        "median_ms": round(statistics.median(times), 2),
        "p95_ms": times[math.ceil(0.95 * len(times)) - 1],
        "rows": measured,
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--sizes", nargs="+", type=int, default=[20, 100])
    parser.add_argument(
        "--splits",
        nargs="+",
        default=["validation", "test", "workload"],
        choices=["validation", "test", "workload"],
    )
    args = parser.parse_args()
    exe = args.binary.resolve(strict=True)
    result = {
        "engine_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
        "results": {},
    }
    for size in args.sizes:
        for split in args.splits:
            r = run_suite(exe, size, split)
            print(
                size,
                split,
                {k: v for k, v in r.items() if k not in ("corpus", "rows")},
                flush=True,
            )
            result["results"][f"{size}-{split}"] = r
    args.output.parent.mkdir(exist_ok=True, parents=True)
    args.output.write_text(
        json.dumps(result, ensure_ascii=False, separators=(",", ":")) + "\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    main()
