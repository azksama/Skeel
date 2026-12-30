"""Verify the stored Codex comparisons without invoking a model."""

import argparse
import hashlib
import json
import tempfile
from pathlib import Path

from codex_compare import CASES, ORDINARY, retrieval_prompt, verification_docs
from corpus import populate, tasks
from prompt_hints import hint, prepare
from run import tokens

HERE = Path(__file__).parent / "results" / "hints"
HOLDOUT = (0, 12, 23, 25)


def read(name):
    return json.loads((HERE / (name + ".json")).read_bytes())


def check_group(files, size, split, methods):
    reports = list(map(read, files))
    first = reports[0]
    ordinary = first["ordinary"]
    docs = verification_docs(size)
    digest = hashlib.sha256(json.dumps(docs, sort_keys=True).encode()).hexdigest()
    rows = {}
    samples = ORDINARY if ordinary else list(tasks(split))
    cases = range(len(samples)) if ordinary else HOLDOUT if split == "test" else CASES
    for report in reports:
        assert report["size"] == size and report["split"] == split
        assert report["ordinary"] == ordinary and report["corpus_sha256"] == digest
        assert report["neutral"] and report["isolated_tools"]
        assert (report["model"], report["cli"]) == (first["model"], first["cli"])
        for r in report["rows"]:
            i, method = r["case"], r["method"]
            assert (i, method) not in rows
            rows[i, method] = r
            kind, query, expected = samples[i]
            assert r["kind"] == kind and r["correct"]
            prompt = query if ordinary else retrieval_prompt(method, query, True)
            assert tokens(prompt) == r["prompt_tokens"]
            if ordinary:
                assert r["no_tools"] and not r["steps"]
            else:
                assert r["exact_reads"] and r["selected"] == r["observed"] == sorted(
                    expected
                )
                assert r["abstained"] == (not expected)
            if method in {"hint", "hint-profile"}:
                replay = r["hint_replay"]
                if replay["ids"]:
                    assert not ordinary and sorted(replay["ids"]) == sorted(expected)
                else:
                    assert replay["tokens"] == 0
                yield size, prompt, replay
    assert set(rows) == {(i, m) for i in cases for m in methods}
    for method in methods:
        batch = [rows[i, method] for i in cases]
        total = sum(r["usage"]["input_tokens"] for r in batch)
        uncached = total - sum(r["usage"]["cached_input_tokens"] for r in batch)
        positive = sum(
            r["usage"]["input_tokens"] for r in batch if not ordinary and r["selected"]
        )
        print(
            files[0],
            method,
            total,
            uncached,
            positive,
            sum(r["exec_calls"] for r in batch),
        )


def verify_context(rows, binary):
    # Reconstruct the same synthetic library and full prompt used for each row.
    # Preferences are deliberately absent. The adapter ignores project settings.
    fingerprints = []
    for size in sorted({s for s, _, _ in rows}):
        with tempfile.TemporaryDirectory() as root:
            home = Path(root)
            populate(home / "skills", verification_docs(size))
            prepare(binary, home)
            for s, prompt, previous in rows:
                if size != s:
                    continue
                context, current = hint(binary, home, prompt)
                for key in ["ids", "tokens"]:
                    assert previous[key] == current[key], (size, key, previous, current)
                fingerprints.append(hashlib.sha256(context.encode()).hexdigest())
    return fingerprints


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--binary", type=Path, help="Recheck the recorded hint inputs locally"
    )
    parser.add_argument(
        "--snapshot",
        type=Path,
        help="Freeze the exact replay context digests using the original trial build",
    )
    args = parser.parse_args()
    print("sample method input uncached positive_input outer_calls")
    rows = []
    for size in (20, 100):
        rows.extend(
            check_group(
                [f"control{size}", f"hints{size}"],
                size,
                "test",
                ["native", "skeel", "hybrid", "hint", "hint-profile"],
            )
        )
    rows.extend(check_group(["unity100"], 100, "validation", ["hint"]))
    rows.extend(check_group(["idle"], 100, "validation", ["clean", "skeel", "hint"]))
    if args.snapshot and not args.binary:
        parser.error("--snapshot requires the measured --binary")
    if args.binary:
        binary = args.binary.resolve(strict=True)
        digests = verify_context(rows, binary)
        if args.snapshot:
            digest = hashlib.sha256(binary.read_bytes()).hexdigest()
            for name in ("hints20", "hints100", "unity100", "idle"):
                assert read(name)["engine_sha256"] == digest
            args.snapshot.write_text(json.dumps(digests, indent=2) + "\n", "utf8")
        else:
            assert digests == read("contexts")
            print(len(digests), "identical hint payloads")
    for group, result in read("evidence")["results"].items():
        offered = [r for r in result["rows"] if r["ids"]]
        assert result["tasks"] == len(result["rows"])
        assert result["offered"] == len(offered) == result["correct_exact"]
        assert all(sorted(r["ids"]) == r["expected"] for r in offered)
        print(group, len(offered), "offers for", result["positive"], "positive prompts")


if __name__ == "__main__":
    main()
