"""Paired, model-free retrieval tasks. Never modify labels based on the results."""

import argparse
import hashlib
import json
import tempfile
import time
from pathlib import Path

from corpus import HERE, library, populate, tasks
from run import client, summary

SUITE = HERE / "workload.tsv"


def cases():
    seen = set()
    for line in SUITE.read_text("utf8").splitlines():
        kind, prompt, answer = line.split("\t")
        assert prompt not in seen
        seen.add(prompt)
        queries = prompt.split("|")
        expected = [set() if a == "-" else set(a.split(",")) for a in answer.split("|")]
        assert len(queries) == len(expected)
        yield kind, queries, expected


def evaluate(c, docs, reverse, case, mode, i):
    kind, queries, expected = case
    calls = []
    loaded = set()
    wrong = 0

    def request(name, args):
        value, measure = c.request(name, args, **{"skeel.azks.fr/discovery": str(i)})
        calls.append(measure)
        return value

    def simple(text):
        if text in reverse:
            return reverse[text]
        if text.startswith("No match"):
            return None
        return json.loads(text)

    if mode == "before":
        answers = []
        for q in queries:
            out = simple(request("search", {"query": q}))
            if isinstance(out, str):
                assert docs[out] == c.parts[0]
                loaded.add(out)
            answers.append(out)
    else:
        raw = request(
            "resolve",
            {"queries": queries, **({"auto": True} if mode == "auto" else {})},
        )
        if len(queries) == 1:
            answers = [simple(raw)]
            if raw in reverse:
                loaded.add(reverse[raw])
        else:
            body = json.loads(raw)
            answers = body["matches"]
            for slug, text in zip(body["files"], c.parts[1:], strict=True):
                assert text == docs[slug] and slug not in loaded
                loaded.add(slug)
            assert loaded == {a for a in answers if isinstance(a, str)}
    recalled = set()
    top = 0
    empty = 0
    labels = set().union(*expected)
    direct = set(loaded)
    per_intent = []
    for answer, relevant in zip(answers, expected, strict=True):
        if isinstance(answer, str):
            wrong += relevant != {answer}
            found = [answer]
        else:
            found = [h["slug"] for h in answer or []]
        assert len(set(found)) == len(found)
        if relevant:
            top += bool(found and found[0] in relevant)
        else:
            empty += not found
        hits = relevant.intersection(found)
        per_intent.append(sorted(hits))
        recalled.update(hits)

    # Same oracle as run.py. Selection cost is measured separately in live Codex.
    for slug in sorted(recalled - loaded):
        assert request("read", {"skill": slug}) == docs[slug]
        loaded.add(slug)
    return {
        "i": i,
        "kind": kind,
        "positive": sum(bool(e) for e in expected),
        "negative": sum(not e for e in expected),
        "empty": empty,
        "top": top,
        "targets": len(labels),
        "hits": len(recalled),
        "per_intent": per_intent,
        "complete": all(
            len(h) == len(e) for h, e in zip(per_intent, expected, strict=True)
        ),
        "direct": len(direct),
        "wrong": wrong,
        "calls": len(calls),
        **{
            k: sum(r[k] for r in calls)
            for k in ["input", "output", "skill_reads", "ms", "cpu_ms", "ops"]
        },
        "rss_mib": max(r["rss_mib"] for r in calls),
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--mode", choices=["before", "resolve", "auto"], required=True)
    parser.add_argument("--sizes", type=int, nargs="+", default=[100, 1000, 10000])
    parser.add_argument("--compare", type=Path)
    args = parser.parse_args()
    exe = args.binary.resolve(strict=True)
    suite = list(cases())
    assert len(suite) >= 200
    assert not {p for _, p, _ in tasks("validation")}.intersection(
        "|".join(q) for _, q, _ in suite
    )
    report = {
        "engine_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
        "suite": hashlib.sha256(SUITE.read_bytes()).hexdigest(),
        "mode": args.mode,
        "sizes": {},
    }
    before = json.loads(args.compare.read_bytes()) if args.compare else None
    failed = []
    for n in args.sizes:
        docs = library(n)
        assert all(set().union(*answers) <= docs.keys() for _, _, answers in suite)
        reverse = {text: slug for slug, text in docs.items()}
        with tempfile.TemporaryDirectory(prefix="skeel-workload-") as root:
            home = Path(root)
            digest = populate(home / "skills", docs)
            with client(exe, home) as c:
                c.request("read", {"skill": "memo"})  # initialize the index
                start = time.monotonic()
                rows = [
                    evaluate(c, docs, reverse, case, args.mode, i)
                    for i, case in enumerate(suite)
                ]
                elapsed = round(time.monotonic() - start, 3)
        scores = {
            k: sum(row[k] for row in rows)
            for k in [
                "positive",
                "negative",
                "empty",
                "top",
                "targets",
                "hits",
                "complete",
                "direct",
                "wrong",
                "calls",
                "input",
                "output",
                "skill_reads",
            ]
        }
        perf = summary(rows)
        print(n, scores, perf, flush=True)
        for row in rows:
            if row["wrong"]:
                failed.append([n, row["i"], "incorrect delivery"])
        if before:
            ref = before["sizes"][str(n)]
            assert before["suite"] == report["suite"] and ref["corpus"] == digest
            for row, control in zip(rows, ref["tasks"], strict=True):
                if any(
                    not set(a).issuperset(b)
                    for a, b in zip(
                        row["per_intent"], control["per_intent"], strict=True
                    )
                ) or any(row[k] < control[k] for k in ("top", "empty")):
                    failed.append([n, row["i"], "regression"])
        for row in rows:
            for k in ("cpu_ms", "ms", "rss_mib", "ops"):
                del row[k]
        report["sizes"][n] = {
            "corpus": digest,
            "scores": scores,
            "perf": perf,
            "seconds": elapsed,
            "tasks": rows,
        }
        report["failures"] = failed
        args.output.parent.mkdir(exist_ok=True, parents=True)
        args.output.write_text(json.dumps(report, separators=(",", ":")) + "\n", "utf8")
    if failed:
        raise SystemExit(failed)


if __name__ == "__main__":
    main()
