"""Replay a known-content conversation. No model or personal library involved."""

import argparse
import hashlib
import json
import tempfile
from pathlib import Path

from corpus import library, populate
from run import client, encode, summary

PREFIX = "skeel.azks.fr/"
SLUGS = ("unity-sparks", "unity-sound", "unity-framerate", "rust-ffi")


def replay(exe, mode):
    docs = library(100)
    for slug in SLUGS:
        docs[slug] += "".join(
            f"\nStep {n}. Reproduce {slug} with fixture {n}. Record the result before changing any inputs.\n"
            for n in range(24)
        )
    retained = mode == "confirmed"
    rows = []
    hits = 0
    overhead = 0
    with tempfile.TemporaryDirectory(prefix="skeel-session-") as root:
        home = Path(root)
        corpus = populate(home / "skills", docs)
        with client(exe, home, "a") as a, client(exe, home, "b") as b:
            receipts = [{}, {}]
            for c in (a, b):
                c.request("read", {"skill": "memo"})
            for turn in range(32):
                slug = SLUGS[turn % len(SLUGS)]
                if turn == 12:
                    # Same-length change, no watcher delay. Never skip this delivery.
                    docs[slug] = docs[slug].replace("Step 0.", "Step A.")
                    (home / "skills" / slug / "SKILL.md").write_bytes(
                        docs[slug].encode()
                    )
                for i, c in enumerate((a, b)):
                    meta = {}
                    explicit = turn == 27
                    name = "search" if mode == "before" else "resolve"
                    args = {"query": slug}
                    if explicit:
                        name, args = "read", {"skill": slug}
                    if retained:
                        meta[PREFIX + "context"] = f"window-{turn // 16}"
                        proof, previous = receipts[i].get(slug, (None, None))
                        if proof:
                            meta[PREFIX + "retained"] = [proof]
                        overhead += len(encode(meta).encode())
                    text, measure = c.request(name, args, **meta)
                    rows.append(measure)
                    must_send = turn < 4 or 16 <= turn < 20 or turn == 12 or explicit
                    if retained and not must_send:
                        assert json.loads(text) == {"retained": slug}
                        assert previous == docs[slug]
                        hits += 1
                    else:
                        assert text == docs[slug]
                        if retained:
                            issued = c.metadata[PREFIX + "receipts"]
                            receipts[i][slug] = (issued[slug], text)
                            overhead += len(
                                encode({PREFIX + "receipts": issued}).encode()
                            )
    return {
        "engine_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
        "corpus": corpus,
        "confirmed": hits,
        "handshake_bytes": overhead,
        "input": sum(r["input"] for r in rows),
        "output": sum(r["output"] for r in rows),
        "main_reads": sum(r["skill_reads"] for r in rows),
        "perf": summary(rows),
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("baseline", type=Path)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    report = {
        mode: replay(
            (args.baseline if mode == "before" else args.binary).resolve(strict=True),
            mode,
        )
        for mode in ("before", "resolve", "confirmed")
    }
    assert len({r["corpus"] for r in report.values()}) == 1
    assert report["confirmed"]["confirmed"] == 44
    args.output.parent.mkdir(exist_ok=True, parents=True)
    args.output.write_text(json.dumps(report, indent=2) + "\n", "utf8")
    print(report)


if __name__ == "__main__":
    main()
