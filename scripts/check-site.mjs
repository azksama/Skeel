// Check the public demo against Skeel's real stdio responses. Never run a skill script.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { runInNewContext } from "node:vm";

const examples = runInNewContext(readFileSync("site/skills.js", "utf8") + "\nskills", {}, { timeout: 1000 });
const catalog = JSON.parse(readFileSync("src/catalog.json", "utf8"));
assert.equal(examples.length, 20);
assert.equal(new Set(examples.map((s) => s.slug)).size, examples.length);
const exe = resolve(process.argv[2] || "src-tauri/target/release/skeel.exe");
const fixture = process.argv[3] && resolve(process.argv[3]);
const root = mkdtempSync(join(tmpdir(), "skeel-demo-"));
const requests = [];
function request(name, args) {
  requests.push(
    JSON.stringify({
      jsonrpc: "2.0",
      id: requests.length + 1,
      method: "tools/call",
      params: { name, arguments: args },
    }),
  );
}
try {
  for (const entry of examples) {
    const { slug, source, query } = entry;
    assert.match(slug, /^[a-z0-9-]+$/);
    const match = /^https:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/blob\/([a-f0-9]{40})\/(.+)\/SKILL\.md$/.exec(
      source,
    );
    assert.ok(match, source);
    const [, repo, revision, path] = match;
    assert.ok(
      catalog.some((c) => c.slug === slug && c.repo === repo && c.path === path),
      "Missing from catalog: " + slug,
    );
    const dir = join(root, "skills", slug);
    mkdirSync(dir, { recursive: true });
    let doc;
    if (fixture) {
      doc = readFileSync(join(fixture, slug, "SKILL.md"), "utf8");
    } else {
      const response = await fetch(
        "https://raw.githubusercontent.com/" + [repo, revision, path, "SKILL.md"].join("/"),
        { redirect: "error", signal: AbortSignal.timeout(20000) },
      );
      assert.equal(response.status, 200, slug);
      doc = await response.text();
    }
    assert.equal(Array.from(doc).length, entry.fileChars, slug);
    writeFileSync(join(dir, "SKILL.md"), doc);
    request("search", { query, limit: 5 });
    request("read", { skill: slug });
    request("search", { query: slug });
  }
  const run = spawnSync(exe, ["--mcp-stdio"], {
    windowsHide: true,
    env: { ...process.env, SKEEL_HOME: root, SKILLMODE_HOME: root },
    input: requests.join("\n") + "\n",
    encoding: "utf8",
    timeout: 60000,
    maxBuffer: 8 << 20,
  });
  assert.equal(run.status, 0, run.error?.message || run.stderr);
  const responses = run.stdout
    .trim()
    .split(/\r?\n/)
    .map((s) => JSON.parse(s));
  assert.equal(responses.length, requests.length);
  const text = (id) => {
    const r = responses.find((m) => m.id === id);
    assert.ok(r.result && !r.result.isError, "MCP request " + id + " failed");
    return r.result.content[0].text;
  };
  const full = examples.reduce((n, e) => n + Math.ceil(e.fileChars / 4), 0);
  for (const [i, entry] of examples.entries()) {
    const search = text(3 * i + 1),
      doc = text(3 * i + 2),
      direct = text(3 * i + 3);
    assert.ok(doc === direct, "Incorrect exact match for " + entry.slug);
    const results = JSON.parse(search);
    assert.equal(results[0].slug, entry.slug);
    assert.equal(results.length, entry.hits, entry.slug);
    assert.equal(Array.from(search).length, entry.searchChars, entry.slug);
    assert.equal(doc, readFileSync(join(root, "skills", entry.slug, "SKILL.md"), "utf8"));
    console.log(entry.slug, Math.ceil(entry.searchChars / 4) + Math.ceil(entry.fileChars / 4), "/", full);
  }
  const listed = examples.reduce((n, e) => n + Math.ceil(e.searchChars / 4), 0);
  console.log(examples.length, "exact matches identical to read. Search + read", full + listed, "direct", full, "saved", listed);
} finally {
  rmSync(root, { recursive: true, force: true });
}
