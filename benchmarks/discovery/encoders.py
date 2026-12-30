"""CPU-only baselines, validation only. Downloads public weights, never uploads text."""

import argparse
import json
import statistics
import time
from pathlib import Path

from corpus import library, tasks

MODELS = {
    "multilingual-e5-small": "761b726dd34fb83930e26aab4e9ac3899aa1fa78",
    "paraphrase-multilingual-MiniLM-L12-v2": "2c4055b12046f11709e9df2c122e59ffbdc2f900",
}


def evaluate(folder, name, revision):
    import numpy as np
    import onnxruntime as ort
    import requests
    from tokenizers import Tokenizer

    folder = folder / name / revision
    for filename in ("tokenizer.json", "onnx/model_quantized.onnx"):
        dest = folder / filename
        if not dest.exists():
            dest.parent.mkdir(parents=True, exist_ok=True)
            with requests.get(
                f"https://huggingface.co/Xenova/{name}/resolve/{revision}/{filename}",
                stream=True,
                timeout=60,
            ) as res:
                res.raise_for_status()
                tmp = dest.with_suffix(".tmp")
                with tmp.open("wb") as out:
                    for part in res.iter_content(2**20):
                        out.write(part)
                tmp.replace(dest)
    tok = Tokenizer.from_file(str(folder / "tokenizer.json"))
    tok.enable_truncation(max_length=128)
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 2
    session = ort.InferenceSession(str(dest), opts, providers=["CPUExecutionProvider"])

    def embed(text, role):
        if "e5" in name:
            text = role + ": " + text
        s = tok.encode(text)
        arrays = {
            "input_ids": s.ids,
            "token_type_ids": s.type_ids,
            "attention_mask": s.attention_mask,
        }
        x = session.run(
            None,
            {
                key.name: np.array([arrays[key.name]], np.int64)
                for key in session.get_inputs()
            },
        )[0]
        v = x[0].mean(axis=0)
        return v / np.linalg.norm(v)

    docs = library(100)
    start = time.perf_counter()
    mat = np.stack(
        [
            embed(slug + " " + text.split("---")[1], "passage")
            for slug, text in docs.items()
        ]
    )
    elapsed = 1000 * (time.perf_counter() - start)
    times = []
    hit = found = pos = needed = 0
    for _, q, targets in tasks("validation"):
        start = time.perf_counter()
        order = np.argsort(-(mat @ embed(q, "query")))
        times.append(1000 * (time.perf_counter() - start))
        if targets:
            pos += 1
            needed += len(targets)
            hit += int(list(docs)[order[0]] in targets)
            found += len(set(targets) & {list(docs)[i] for i in order[:5]})
    return {
        "model": name,
        "revision": revision,
        "onnx_bytes": dest.stat().st_size,
        "top1": hit / pos,
        "recall5": found / needed,
        "index100_ms": round(elapsed, 2),
        "median_ms": round(statistics.median(times), 2),
        "ort": ort.__version__,
    }


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("cache", type=Path)
    args = p.parse_args()
    for model, rev in MODELS.items():
        print(json.dumps(evaluate(args.cache, model, rev)), flush=True)
