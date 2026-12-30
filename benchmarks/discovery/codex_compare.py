"""Live, opt-in Codex CLI comparison. Only synthetic fixtures go in prompts."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import time
import uuid
from contextlib import contextmanager, nullcontext
from pathlib import Path

from corpus import library, populate, tasks
from run import tokens

# Same four validation prompts across methods. Never optimize the ranker on these runs.
CASES = [0, 10, 17, 20]
# Deliberately omit all references to libraries, tools or discovery.
ORDINARY = [
    ("arithmetic", "Combien font 17 + 25 ? Réponds uniquement avec le nombre.", "42"),
    (
        "uppercase",
        "Mets le mot « mardi » en majuscules. Renvoie uniquement ce mot.",
        "MARDI",
    ),
]


@contextmanager
def scratch():
    # Windows TemporaryDirectory uses a private ACL unreadable by the
    # restricted Codex token. Inherit the build directory's standard ACL.
    parent = (Path(__file__).resolve().parents[2] / "src-tauri" / "target").resolve()
    root = parent / ("skeel-codex-" + uuid.uuid4().hex)
    root.mkdir(parents=True)
    try:
        yield root
    finally:
        if root.resolve().parent == parent and not root.is_symlink():
            shutil.rmtree(root)


def tool_stats(items, codes):
    """Count outer Codex steps separately from the tools called inside them."""
    steps = []
    observed = []
    response_tokens = 0
    for item in items:
        kind = item["type"]
        if kind == "tool_call":
            steps.append("exec" if item.get("tool") == "exec" else "other")
            continue
        if kind == "mcp_tool_call":
            if item.get("server") != "skeel" or item.get("tool") not in {
                "search",
                "read",
                "resolve",
                "list_mcp_resources",
                "list_mcp_resource_templates",
            }:
                raise RuntimeError(
                    f"Unexpected MCP tool in retrieval benchmark: {item.get('server')!r} / {item.get('tool')!r}"
                )
            steps.append(item["tool"])
            result = item.get("result") or {}
            text = "\n".join(
                part["text"]
                for part in result.get("content", [])
                if part.get("type") == "text"
            )
            response_tokens += tokens(text)
        elif kind == "command_execution":
            steps.append("shell")
            text = item.get("aggregated_output") or ""
        else:
            continue
        # The model can return correct codes after reading extra documents.
        # Keep only fixture IDs and counts, never commands, arguments or output.
        observed.extend(
            codes[c] for c in re.findall(r"V[0-9a-f]{12}", text) if c in codes
        )
    return {
        "steps": steps,
        "exec_calls": steps.count("exec"),
        "commands": steps.count("shell"),
        "mcp": sum(
            steps.count(tool)
            for tool in (
                "search",
                "read",
                "resolve",
                "list_mcp_resources",
                "list_mcp_resource_templates",
            )
        ),
        "mcp_text_tokens": response_tokens,
        "observed": sorted(observed),
    }


def verification_docs(size):
    return {
        s: t
        + "\nVerification code V"
        + hashlib.sha256(t.encode()).hexdigest()[:12]
        + "\n"
        for s, t in library(size).items()
    }


def retrieval_prompt(method, query, neutral, source=""):
    access = "skeel" if method in {"hybrid", "auto", "hint", "hint-profile"} else method
    location = {
        "native": "the project .agents/skills folder (native discovery)",
        "skeel": "Skeel MCP only. No shell"
        if neutral
        else "Skeel MCP only, use read or search directly. No shell",
        "full": "inline text only. No shell",
    }[access]
    return (
        f"Test library source: {location}. Retrieval evaluation only. Do not solve the task. Use only the supplied library. Read the SKILL.md of the most specific "
        "skill for each requested capability. Return ONLY the verification codes from the matching "
        "files, space separated. If none are relevant return NONE. No writes, scripts, external "
        "search or network. Never inspect outside the project. Task: " + query + source
    )


def run(
    cli,
    exe,
    base,
    docs,
    model,
    method,
    query,
    ordinary_answer=None,
    isolated_tools=False,
    neutral=False,
):
    workspace = base / "project"
    if not workspace.exists():
        workspace.mkdir()
        subprocess.run(["git", "init", "-q", str(workspace)], check=True)
    home = base / "home"
    home.mkdir(exist_ok=True)
    env = dict(os.environ)
    env["CODEX_HOME"] = env.get("CODEX_HOME", str(Path.home() / ".codex"))
    env.update(HOME=str(home), USERPROFILE=str(home))
    env["PYTHONUTF8"] = "1"
    args = [
        cli,
        "-a",
        "never",
        "exec",
        "--ephemeral",
        "--ignore-user-config",
        "--skip-git-repo-check",
        "--no-read-memories",
        "--no-subagents",
        "--web-search",
        "disabled",
        "--json",
        "--effort",
        "low",
        "--model",
        model,
        "--sandbox",
        "read-only",
        "-C",
        str(workspace),
    ]
    if isolated_tools:
        args += ["--disable", "apps", "--disable", "plugins"]
    if os.name == "nt":
        args += ["-c", 'windows.sandbox="unelevated"']
    source = ""
    if method == "native":
        populate(workspace / ".agents" / "skills", docs)
    elif method in {"skeel", "hybrid", "auto", "hint", "hint-profile"}:
        hybrid = method in {"hybrid", "hint-profile"}
        local = base / method
        if not (local / "skills").exists():
            populate(local / "skills", docs)
        # One opt-in project profile, derived from the fixture, independent of the task.
        if hybrid:
            project = {
                "preferred": sorted(s for s in docs if s.startswith("unity-")),
                "codexGuide": True,
                "autoResolve": True,
            }
            (local / "settings.json").write_text(
                json.dumps({"projects": {"game": project}}), "utf8"
            )
        # A cold project guide may initialize the full index during the handshake.
        if len(docs) >= 10000:
            args += ["-c", "mcp_servers.skeel.startup_timeout_sec=120"]
        args += [
            "-c",
            'mcp_servers.skeel.tools.resolve.approval_mode="approve"',
            "-c",
            'mcp_servers.skeel.tools.read.approval_mode="approve"',
            "-c",
            'mcp_servers.skeel.tools.search.approval_mode="approve"',
            "-c",
            "mcp_servers.skeel.command=" + json.dumps(str(exe)),
            "-c",
            'mcp_servers.skeel.args=["--mcp-stdio","--read-only"]',
            "-c",
            "mcp_servers.skeel.env={SKEEL_HOME="
            + json.dumps(str(local))
            + ',SKEEL_READ_ONLY="1",SKEEL_AUTO_RESOLVE='
            + json.dumps("1" if method == "auto" else "0")
            + ",SKEEL_PROJECT="
            + json.dumps("game" if hybrid else "")
            + "}",
        ]
    elif method == "full":
        source = "\nLibrary:\n" + "\n".join(
            f"{slug}/SKILL.md\n{text}" for slug, text in docs.items()
        )
    prompt = (
        query
        if ordinary_answer is not None
        else retrieval_prompt(method, query, neutral, source)
    )
    replay = None
    if method in {"hint", "hint-profile"}:
        # Replay the actual hook output using ephemeral developer context.
        # This does not install, approve or disable any hooks on the account.
        from prompt_hints import hint, prepare

        prepare(exe, local)
        context, replay = hint(exe, local, prompt)
        if context:
            args += ["-c", "developer_instructions=" + json.dumps(context)]
    start = time.monotonic()
    p = subprocess.run(
        args,
        input=prompt.encode(),
        check=False,
        cwd=workspace,
        capture_output=True,
        env=env,
        timeout=180,
    )
    elapsed = round(time.monotonic() - start, 2)
    if p.returncode:
        raise RuntimeError(
            f"Codex failed ({p.returncode}): "
            + p.stderr.decode("utf8", "replace")[-420:]
        )
    events = [
        json.loads(line) for line in p.stdout.splitlines() if line.startswith(b"{")
    ]
    usage = next(e["usage"] for e in events if e["type"] == "turn.completed")
    items = [e["item"] for e in events if e["type"] == "item.completed"]
    answer = next(
        (it["text"] for it in reversed(items) if it["type"] == "agent_message"), ""
    )
    used = set(re.findall(r"V[0-9a-f]{12}", answer))
    codes = {
        code: slug
        for slug, text in docs.items()
        for code in re.findall(r"V[0-9a-f]{12}", text)
    }
    result = dict(
        seconds=elapsed,
        usage=usage,
        **tool_stats(items, codes),
        selected=sorted(codes.get(code, "unknown") for code in used),
        abstained=answer.strip() == "NONE",
        prompt_tokens=tokens(prompt),
    )
    if replay is not None:
        result["hint_replay"] = replay
    if ordinary_answer is not None:
        result["correct"] = answer.strip() == ordinary_answer
        result["no_tools"] = not result["steps"]
        if replay is not None:
            result["no_hint"] = not replay["ids"] and not replay["tokens"]
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--model", default="gpt-6.3-astra")
    parser.add_argument(
        "--methods",
        nargs="+",
        choices=["native", "skeel", "hybrid", "auto", "full", "hint", "hint-profile"],
        default=["native", "skeel", "full"],
    )
    parser.add_argument("--cases", nargs="+", type=int)
    parser.add_argument("--split", choices=["validation", "test"], default="validation")
    parser.add_argument(
        "--size", type=int, choices=[20, 50, 100, 1000, 10000], default=100
    )
    parser.add_argument(
        "--neutral",
        action="store_true",
        help="Let Codex choose MCP tools without naming any in the prompt",
    )
    parser.add_argument(
        "--idle",
        action="store_true",
        help="Measure ordinary prompts with no retrieval instruction, plus an empty-project control",
    )
    parser.add_argument(
        "--baseline",
        type=Path,
        help="Pair Skeel with an earlier executable using the same prompt and corpus",
    )
    parser.add_argument(
        "--isolated-tools",
        action="store_true",
        help="Disable unrelated Codex apps and plugins for these ephemeral processes only",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Fail on a wrong answer, extra or missing retrieved files, or tool use or hints on ordinary prompts",
    )
    parser.add_argument(
        "--resume",
        action="store_true",
        help="Continue an interrupted comparison without replacing completed observations",
    )
    args = parser.parse_args()
    if args.size > 100 and "full" in args.methods and not args.idle:
        parser.error(
            "Use --methods native skeel for large libraries. Inline prompts are limited to 100 skills."
        )
    if args.baseline and "skeel" not in args.methods:
        parser.error("--baseline requires the skeel method")
    cli = shutil.which("codex")
    if not cli:
        raise SystemExit("Install and sign in to Codex CLI first")
    exe = args.binary.resolve(strict=True)
    cases = list(tasks(args.split))
    if args.split == "test" and not args.cases:
        parser.error("Choose explicit --cases for the test split")
    report = {
        "engine_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
        "cli": subprocess.check_output([cli, "--version"]).decode().strip(),
        "model": args.model,
        "rows": [],
    }
    if args.idle and args.cases:
        parser.error("--idle uses its own ordinary prompts")
    methods = args.methods.copy()
    report["isolated_tools"] = args.isolated_tools
    report["ordinary"] = args.idle
    report["size"] = args.size
    report["neutral"] = args.neutral
    report["split"] = args.split
    previous = None
    if args.baseline:
        previous = args.baseline.resolve(strict=True)
        methods.insert(0, "baseline")
        report["baseline_sha256"] = hashlib.sha256(previous.read_bytes()).hexdigest()
    docs = verification_docs(args.size)
    report["full_tokens"] = sum(tokens(v) for v in docs.values())
    args.output.parent.mkdir(exist_ok=True, parents=True)
    report["corpus_sha256"] = hashlib.sha256(
        json.dumps(docs, sort_keys=True).encode()
    ).hexdigest()
    indices = range(len(ORDINARY)) if args.idle else (args.cases or CASES)
    completed = set()
    if args.resume:
        saved = json.loads(args.output.read_bytes())
        for field in (
            "cli",
            "model",
            "size",
            "engine_sha256",
            "baseline_sha256",
            "corpus_sha256",
            "ordinary",
            "isolated_tools",
            "neutral",
            "split",
        ):
            if saved.get(
                field, "validation" if field == "split" else None
            ) != report.get(field):
                parser.error(f"Cannot resume with different {field}")
        for row in saved["rows"]:
            key = row["case"], row["method"]
            if (
                key in completed
                or row["case"] not in indices
                or row["method"] not in [*methods, "clean"]
            ):
                parser.error("Unexpected case or method in partial results")
            completed.add(key)
            report["rows"].append(row)
    for pos, i in enumerate(indices):
        kind, query, target = ORDINARY[i] if args.idle else cases[i]
        if not args.idle and not set(target).issubset(docs):
            parser.error(f"Case {i} requires skills absent from this library")
        # Alternate which executable goes first. Hold the working directory
        # constant for idle comparisons, to keep path tokenization identical.
        order = methods[::-1] if args.baseline and pos % 2 else methods
        if args.idle:
            # Populate .agents/skills last so the controls cannot see it.
            order = [
                "clean",
                *(
                    m
                    for m in order
                    if m
                    in {"baseline", "skeel", "auto", "hybrid", "hint", "hint-profile"}
                ),
            ]
            if "native" in methods:
                order.append("native")
        with scratch() if args.idle else nullcontext() as shared:
            for method in order:
                if (i, method) in completed:
                    continue
                binary, access = (
                    (previous, "skeel") if method == "baseline" else (exe, method)
                )
                with nullcontext(shared) if shared else scratch() as directory:
                    result = run(
                        cli,
                        binary,
                        directory,
                        docs,
                        args.model,
                        access,
                        query,
                        target if args.idle else None,
                        args.isolated_tools,
                        args.neutral,
                    )
                if not args.idle:
                    result["correct"] = (
                        sorted(target) == result["selected"]
                        and bool(target) != result["abstained"]
                    )
                    if method != "full":
                        result["exact_reads"] = result["observed"] == sorted(target)
                row = dict(case=i, kind=kind, method=method, **result)
                print(row, flush=True)
                report["rows"].append(row)
                args.output.write_text(json.dumps(report, indent=2) + "\n", "utf8")
    if args.check:
        for row in report["rows"]:
            if not all(
                row.get(k, True)
                for k in ("correct", "exact_reads", "no_tools", "no_hint")
            ):
                raise SystemExit(
                    f"Failed {row['method']} on {row['kind']}. See {args.output}"
                )


if __name__ == "__main__":
    main()
