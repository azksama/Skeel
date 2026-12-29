// Compare binaries against the same immutable corpus. Never print skill content.
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { spawnSync } from "node:child_process";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
const [skills, ...binaries] = process.argv.slice(2);
assert.ok(skills && binaries.length, "node scripts/bench-mcp.mjs <skills> <old.exe> [new.exe]");
const temp = fs.realpathSync(os.tmpdir()),
  base = fs.mkdtempSync(path.join(temp, "skeel-bench-"));
const tokenizer = process.env.SKEEL_TOKENIZER
  ? createRequire(import.meta.url)(process.env.SKEEL_TOKENIZER).getEncoding("o200k_base")
  : null;
const measure = (s) => (tokenizer ? tokenizer.encode(s, "all").length : Math.ceil([...s].length / 4));
const call = (name, args) => ["tools/call", { name, arguments: args }];
const requests = [
  ["initialize", { protocolVersion: "2025-03-26" }],
  ["tools/list", {}],
  call("search", { query: "" }),
  call("search", { query: "adaptive", limit: 3 }),
  call("read", { skill: "adaptive" }),
  call("execute", { code: "skills.list().sort().slice(0,5)" }),
];
try {
  fs.cpSync(skills, path.join(base, "skills"), {
    recursive: true,
    filter: (f) => !fs.lstatSync(f).isSymbolicLink(),
  });
  for (const binary of binaries) {
    const c = spawnSync(path.resolve(binary), ["--mcp-stdio"], {
      encoding: "utf8",
      timeout: 45000,
      windowsHide: true,
      maxBuffer: 16 << 20,
      cwd: base,
      env: { ...process.env, SKEEL_HOME: base, SKILLMODE_HOME: base },
      input:
        requests
          .map(([method, params], id) => JSON.stringify({ jsonrpc: "2.0", id, method, params }))
          .join("\n") + "\n",
    });
    assert.equal(c.status, 0, c.stderr);
    const rows = c.stdout
      .trim()
      .split(/\r?\n/)
      .map((x) => JSON.parse(x))
      .sort((a, b) => a.id - b.id)
      .map((r) => {
        assert.ok(!r.error && !r.result.isError);
        return r.result;
      });
    const texts = rows.slice(2).map((r) => r.content[0].text);
    assert.equal(JSON.parse(texts[1])[0].slug, "adaptive");
    assert.equal(texts[2], fs.readFileSync(path.join(skills, "adaptive", "SKILL.md"), "utf8"));
    console.log(
      JSON.stringify({
        version: rows[0].serverInfo.version,
        unit: tokenizer ? "o200k_base" : "local_chars_div_4",
        skills: JSON.parse(texts[0]).length,
        instructions: measure(rows[0].instructions),
        tools: measure(JSON.stringify(rows[1].tools)),
        index: measure(texts[0]),
        search: measure(texts[1]),
        read: measure(texts[2]),
        execute: measure(texts[3]),
      }),
    );
  }
} finally {
  assert.equal(fs.realpathSync(base), base);
  assert.equal(path.dirname(base), temp);
  assert.match(path.basename(base), /^skeel-bench-\w{6}$/);
  fs.rmSync(base, { recursive: true });
}
