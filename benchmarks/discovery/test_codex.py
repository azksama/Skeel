"""Local regressions. Never invoke a model or use a live library."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from codex_compare import ORDINARY, run, tool_stats
from run import tokens

ROOT = Path(__file__).resolve().parents[2]


class CodexBenchmark(unittest.TestCase):
    def test_idle_task_has_no_discovery_instruction(self):
        for _, task, answer in ORDINARY:
            events = [
                {
                    "type": "item.completed",
                    "item": {"type": "agent_message", "text": answer},
                },
                {"type": "turn.completed", "usage": {}},
            ]
            response = subprocess.CompletedProcess(
                [], 0, stdout=b"\n".join(json.dumps(e).encode() for e in events)
            )
            with (
                tempfile.TemporaryDirectory() as temp,
                patch("codex_compare.subprocess.run", return_value=response) as proc,
            ):
                for method in ["clean", "skeel", "native"]:
                    result = run(
                        "codex",
                        "skeel",
                        Path(temp),
                        {"example": "not for the prompt"},
                        "test",
                        method,
                        task,
                        answer,
                    )
                    self.assertEqual(proc.call_args.kwargs["input"], task.encode())
                    self.assertTrue(result["correct"] and result["no_tools"])
                    self.assertNotIn(b"skill", task.lower().encode())

    def test_hint_replay_uses_only_ephemeral_context_and_leaves_prompt_unchanged(self):
        events = [
            {
                "type": "item.completed",
                "item": {"type": "agent_message", "text": "NONE"},
            },
            {"type": "turn.completed", "usage": {}},
        ]
        response = subprocess.CompletedProcess(
            [], 0, stdout=b"\n".join(json.dumps(e).encode() for e in events)
        )
        with (
            tempfile.TemporaryDirectory() as temp,
            patch("codex_compare.subprocess.run", return_value=response) as proc,
            patch("prompt_hints.prepare") as prepare,
            patch("prompt_hints.hint") as hint,
        ):
            baseline = None
            for method, context in [
                ("skeel", ""),
                ("hint", ""),
                ("hint-profile", 'IDs ["example"]'),
            ]:
                stats = {
                    "ids": ["example"] if context else [],
                    "tokens": tokens(context),
                }
                hint.return_value = context, stats
                result = run(
                    "codex",
                    "skeel",
                    Path(temp),
                    {"example": "hidden body"},
                    "test",
                    method,
                    "request",
                    neutral=True,
                )
                prompt = proc.call_args.kwargs["input"]
                args = proc.call_args.args[0]
                self.assertIn("--ignore-user-config", args)
                self.assertFalse(any("trust" in arg or "hooks." in arg for arg in args))
                self.assertEqual(
                    [arg for arg in args if arg.startswith("developer_instructions=")],
                    ["developer_instructions=" + json.dumps(context)]
                    if context
                    else [],
                )
                self.assertNotIn(b"hidden body", prompt)
                if method == "skeel":
                    baseline = prompt
                    hint.assert_not_called()
                    prepare.assert_not_called()
                else:
                    self.assertEqual(prompt, baseline)
                    self.assertEqual(hint.call_args.args[-1].encode(), prompt)
                    self.assertEqual(result["hint_replay"], stats)
            self.assertEqual(prepare.call_count, 2)

    def test_nested_calls_preserve_duplicate_loads_without_recording_text(self):
        call = {
            "type": "mcp_tool_call",
            "server": "skeel",
            "tool": "read",
            "arguments": {"skill": "private"},
            "result": {"content": [{"type": "text", "text": "private V123456789abc"}]},
        }
        code = {"V123456789abc": "sample"}
        stats = tool_stats([call, call, {"type": "tool_call", "tool": "exec"}], code)
        self.assertEqual(stats["mcp"], 2)
        self.assertEqual(stats["exec_calls"], 1)
        self.assertEqual(stats["observed"], ["sample", "sample"])
        self.assertNotIn("private", json.dumps(stats))
        self.assertEqual(stats["mcp_text_tokens"], 2 * tokens("private V123456789abc"))
        shell = tool_stats(
            [{"type": "command_execution", "aggregated_output": "V123456789abc"}], code
        )
        self.assertEqual(shell["observed"], ["sample"])
        self.assertEqual(shell["mcp_text_tokens"], 0)

    def test_manifest_multiple_blocks_and_resource_probes(self):
        codes = {"V123456789abc": "a", "V123456789abd": "b"}
        blocks = ['{"matches":["a","b"],"files":["a","b"]}', *codes]
        call = {
            "type": "mcp_tool_call",
            "server": "skeel",
            "tool": "resolve",
            "result": {"content": [{"type": "text", "text": t} for t in blocks]},
        }
        probe = {
            "type": "mcp_tool_call",
            "server": "skeel",
            "tool": "list_mcp_resources",
        }
        stats = tool_stats([probe, call], codes)
        self.assertEqual(stats["mcp"], 2)
        self.assertEqual(stats["observed"], ["a", "b"])
        self.assertEqual(stats["mcp_text_tokens"], tokens("\n".join(blocks)))
        with self.assertRaises(RuntimeError):
            tool_stats([{**call, "tool": "install"}], codes)

    def test_codex_hint_fits_the_previous_standalone_budget(self):
        binary = "skeel.exe" if os.name == "nt" else "skeel"
        exe = Path(
            os.environ.get(
                "SKEEL_EXE", ROOT / "src-tauri" / "target" / "release" / binary
            )
        ).resolve(strict=True)
        for read_only, budget in [(True, 17), (False, 33)]:
            init = {
                "id": 1,
                "jsonrpc": "2.0",
                "method": "initialize",
                "params": {
                    "clientInfo": {"name": "codex-mcp-client", "version": "0.180.0"}
                },
            }
            with tempfile.TemporaryDirectory() as temp:
                p = subprocess.run(
                    [exe, "--mcp-stdio"],
                    cwd=temp,
                    env={
                        **os.environ,
                        "SKEEL_HOME": temp,
                        "SKEEL_READ_ONLY": "1" if read_only else "0",
                    },
                    input=json.dumps(init).encode() + b"\n",
                    capture_output=True,
                    timeout=20,
                    check=True,
                )
            hint = json.loads(p.stdout)["result"]["instructions"]
            self.assertLessEqual(tokens(hint), budget)
            self.assertIn("tools.mcp__skeel__resolve({queries})", hint)
            self.assertNotIn("read({skill})", hint)
            self.assertIn("directly", hint)
            self.assertEqual("install" in hint, not read_only)


if __name__ == "__main__":
    unittest.main()
