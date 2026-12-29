// Public, pinned examples. Expected labels are an editorial judgement. These
// documents are never used by build.rs. Measure all predictions, not just hits.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync, mkdtempSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { runInNewContext } from "node:vm";

const accepted = {
  "agent-browser": ["browser-automation", "web", "cli"],
  brainstorming: ["planning", "product"],
  "canvas-design": ["design", "images", "pdf"],
  docx: ["office", "docs", "word"],
  "find-skills": ["skills"],
  "frontend-design": ["design", "web"],
  "mcp-builder": ["mcp", "api"],
  pdf: ["pdf", "ocr"],
  pptx: ["presentations", "office"],
  "remotion-best-practices": ["video", "animation", "react"],
  "skill-creator": ["skills", "tests"],
  "supabase-postgres-best-practices": ["sql", "performance", "postgres"],
  "systematic-debugging": ["debug", "tests"],
  "test-driven-development": ["tests"],
  "vercel-composition-patterns": ["react", "web"],
  "vercel-react-best-practices": ["react", "web", "performance"],
  "web-design-guidelines": ["web", "accessibility", "design"],
  "webapp-testing": ["tests", "web", "browser-automation", "debug"],
  "writing-plans": ["planning", "product"],
  xlsx: ["spreadsheets", "office", "data"],
  "gh-fix-ci": ["github", "devops", "debug", "tests"],
  "adaptive": ["mobile", "design", "android", "compose", "kotlin"],
  "doc-coauthoring": ["writing", "docs", "planning"],
  "gh-address-comments": ["github", "git"],
  "animation-vocabulary": ["design", "animation"],
  "jupyter-notebook": ["data", "python"],
  "aspnet-core": ["web", "api", "dotnet"],
  "cloudflare-deploy": ["cloudflare", "devops"],
  "react-native-skills": ["react", "mobile", "performance", "android", "ios", "animation"],
  "verification-before-completion": ["tests"],
  "gestures": ["design", "animation", "mobile"],
  "mobile-native": ["design", "mobile", "animation", "ios", "android", "react"],
  "improve-animations": ["design", "animation"],
  "emil-design-eng": ["design", "web", "animation", "accessibility"],
  "agp-9-upgrade": ["android", "kotlin"],
  "camerax": ["android", "mobile"],
  "android-cli": ["android", "cli"],
  "appfunctions": ["android", "ai", "api"],
  "edge-to-edge": ["android", "compose", "kotlin", "mobile", "design"],
  "navigation-3": ["android", "compose", "kotlin"],
  "testing-setup": ["android", "tests"],
  "migrate-xml-views-to-jetpack-compose": ["android", "kotlin", "compose"],
  "wear-compose-m3": ["android", "compose", "kotlin", "design"],
  "r8-analyzer": ["android", "performance"],
  "play-policy-insights": ["android", "api"],
  "verified-email": ["email", "android", "authentication", "api", "security"],
};
const revisions = {
  "openai/skills": "49f948faa9258a0c61caceaf225e179651397431",
  "android/skills": "c3391a1fd07434c7d4e4b34838cbca26e5f569d0",
  "anthropics/skills": "719bc4d770751e89b8937629f83a2f87bcdef070",
  "emilkowalski/skills": "3ee2f065beba5b627beba0217d79d17b9c2a8423",
  "vercel-labs/agent-skills": "18e8440f8e9eebe072fe1617bf19af957e942a97",
  "obra/superpowers": "522986dabe61efd8bee711a6ffe30df679cf6195"
};
const [binary = "src-tauri/target/release/skeel.exe", local] = process.argv.slice(2);
const examples = runInNewContext(readFileSync("site/skills.js", "utf8") + "\nskills", {}, { timeout: 1000 });
const catalog = JSON.parse(readFileSync("src/catalog.json", "utf8"));
for (const slug of Object.keys(accepted)) {
  if (examples.some((e) => e.slug === slug)) continue;
  const { repo, path } = catalog.find(c => c.slug === slug);
  examples.push({ slug, source: "https://github.com/" + repo + "/blob/" + revisions[repo] + "/" + path + "/SKILL.md" });
}
assert.deepEqual(Object.keys(accepted).sort(), Array.from(examples, (e) => e.slug).sort());
const home = mkdtempSync(join(tmpdir(), "skeel-labels-"));
try {
  for (const { slug, source, fileChars } of examples) {
    assert.match(source, /^https:\/\/github\.com\/[\w.-]+\/[\w.-]+\/blob\/[a-f0-9]{40}\/.+\/SKILL\.md$/);
    const upstream = source.replace("github.com", "raw.githubusercontent.com").replace("/blob/", "/");
    const doc = local
      ? readFileSync(join(local, slug, "SKILL.md"), "utf8")
      : await fetch(upstream, { redirect: "error", signal: AbortSignal.timeout(20000) }).then((r) => {
          assert.equal(r.status, 200);
          return r.text();
        });
    if (fileChars) assert.equal(Array.from(doc).length, fileChars);
    assert.doesNotMatch(doc, /^tags:/mi, "Do not count author tags");
    const dest = join(home, "skills", slug);
    mkdirSync(dest, { recursive: true });
    writeFileSync(join(dest, "SKILL.md"), doc);
  }
  const query = {jsonrpc:"2.0", id:1, method:"tools/call", params:{name:"search",arguments:{query:""}}};
  const run = spawnSync(resolve(binary), ["--mcp-stdio"], {
    windowsHide: true,
    env: { ...process.env, SKEEL_HOME: home, SKILLMODE_HOME: home },
    input: JSON.stringify(query) + "\n", encoding: "utf8", timeout: 30000,
  });
  assert.equal(run.status, 0, run.stderr);
  const hits = JSON.parse(JSON.parse(run.stdout).result.content[0].text);
  assert.equal(hits.length, examples.length);
  let covered = 0, correct = 0, first = 0, total = 0;
  for (const {slug, tags = []} of hits) {
    const good = tags.filter(t => accepted[slug].includes(t));
    console.log(slug, tags.map(t => good.includes(t) ? t : "!" + t).join(", "));
    covered += Number(good.length > 0);
    first += Number(accepted[slug].includes(tags[0]));
    correct += good.length;
    total += tags.length;
  }
  console.log({ first, covered, documents: hits.length, correct, total, precision: correct / total });
  if (!process.env.SKEEL_TAG_BASELINE) {
    assert.ok(first >= 41 && covered >= 43 && correct / total >= 0.85);
  }
} finally {
  rmSync(home, { recursive: true, force: true });
}
