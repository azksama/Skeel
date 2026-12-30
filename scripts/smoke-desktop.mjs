// Run a packaged development specimen against disposable local state.
import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync, cpSync, lstatSync } from "node:fs";
import { createHash } from "node:crypto";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createServer } from "node:net";
import { setTimeout as delay } from "node:timers/promises";
import assert from "node:assert/strict";
import { chromium, expect } from "@playwright/test";

const exe = resolve(process.argv[2] || "src-tauri/target/release/skeel.exe");
const sample = process.argv[3];
const root = mkdtempSync(join(tmpdir(), "skeel-windows-"));
const skills = join(root, "skills"),
  extra = join(root, "fixture");
console.log("Test outputs", root);
const port = () =>
  new Promise((resolve, reject) => {
    const server = createServer();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
const http = await port(),
  debug = await port();
const env = {
  ...process.env,
  SKEEL_HOME: root,
  SKILLMODE_HOME: root,
  WEBVIEW2_USER_DATA_FOLDER: join(root, "webview"),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=" + debug,
};
const settings = {
  port: http,
  preferredTransport: "stdio",
  customScanDirs: [extra],
  language: "fr",
  onboardingCompleted: true,
  checkAppUpdates: false,
  checkSkillUpdates: false,
  updateChannel: "stable",
};
writeFileSync(join(root, "settings.json"), JSON.stringify(settings));
if (sample) cpSync(sample, skills, { recursive: true, filter: (f) => !lstatSync(f).isSymbolicLink() });
if (!existsSync(skills)) mkdirSync(skills);
for (const [name, desc] of [
  ["review-example", "Check the accessibility of the user interface."],
  ["unit-example", "Test JavaScript APIs and run TypeScript unit tests."],
]) {
  const dir = join(skills, name);
  mkdirSync(dir);
  writeFileSync(
    join(dir, "SKILL.md"),
    "---\nname: " + name + "\ndescription: " + desc + "\n---\n# " + name + "\n" + desc,
  );
  cpSync(dir, join(extra, name), { recursive: true });
}
writeFileSync(join(extra, "unit-example", "notes.txt"), "Local change");
const example = JSON.stringify({
  jsonrpc: "2.0",
  id: 1,
  method: "tools/call",
  params: { name: "search", arguments: { query: "accessibility", limit: 2 }, _meta: { model: "claude-sonnet-4-6" } },
});
const specimen = spawnSync(exe, ["--mcp-stdio"], {
  windowsHide: true,
  env,
  encoding: "utf8",
  input: example + "\n",
  timeout: 30000,
});
assert.equal(specimen.status, 0, specimen.stderr);
const cmd = (args = []) => spawn(exe, args, { env, windowsHide: true, stdio: "ignore" });
// This is the protocol URL as delivered by Windows after clicking on skills.sh.
const findSkills = "https://github.com/vercel-labs/skills#skeel-skill=find-skills";
const shellLink = (url) => "skeel://install/?url=" + encodeURIComponent(url);
const app = cmd([shellLink(findSkills)]);
const errors = [];
let browser, p;
try {
  const cdp = "http://127.0.0.1:" + debug;
  for (let i = 0; i < 200; i++) {
    if (app.exitCode !== null) throw new Error("Skeel stopped at startup " + app.exitCode);
    try {
      if (
        (await fetch(cdp + "/json/list").then((r) => r.json())).some((t) => t.url.includes("tauri.localhost"))
      )
        break;
    } catch {}
    await delay(120);
  }
  browser = await chromium.connectOverCDP(cdp, { timeout: 10000 });
  const targets = await fetch(cdp + "/json/list").then((r) => r.json());
  console.log(
    "WebView targets",
    targets.map((t) => [t.type, t.url]),
  );
  for (let i = 0; i < 60 && !p; i++) {
    p = browser
      .contexts()
      .flatMap((c) => c.pages())
      .find((x) => x.url().includes("tauri.localhost"));
    if (!p) await delay(80);
  }
  if (!p)
    console.log(
      "Playwright targets",
      browser.contexts().flatMap((c) => c.pages().map((x) => x.url())),
    );
  assert.ok(p, "No WebView2 window in test profile");
  p.on("pageerror", (e) => errors.push(e.message));
  p.setDefaultTimeout(7500);
  const el = (sel) => p.locator(sel).first();
  const click = async (sel) => {
    await el(sel).click();
    await delay(205);
  };
  const shot = async (label) => {
    await delay(240);
    await p.screenshot({ path: join(root, label + ".png"), timeout: 7000 });
  };
  const home = () => click(".brand-link");
  const button = (name) => p.getByRole("button", { name, exact: true }).first();
  const invoke = (name, args = {}) =>
    p.evaluate(([cmd, args]) => window.__TAURI_INTERNALS__.invoke(cmd, args), [name, args]);
  await el(".home-columns section:first-child .home-item strong").waitFor();
  await expect(el(".github-origin strong")).toHaveText("vercel-labs/skills");
  await expect(el(".github-origin code")).toContainText("find-skills");
  await button("Annuler").click();
  assert.ok(!existsSync(join(skills, "find-skills")));
  console.log("Cold shell activation from skills.sh and cancellation passed");
  const status = await invoke("get_server_status");
  assert.equal(status.port, http);
  assert.ok(status.running);
  assert.ok(status.storePath.includes(root));
  await expect(p.locator(".topnav nav button")).toHaveCount(4);
  await expect(el(".overview .stat strong")).not.toHaveText("—");
  console.log("Home", status.skillsCount, "skills", await p.locator(".stat strong").allTextContents());
  await shot("home");
  await el(".mcp-indicator").hover();
  await expect(el("#server-tip")).toBeVisible();
  await shot("hover");
  // Mouse hover must be dismissible even without moving the keyboard focus.
  await p.keyboard.press("Escape");
  await expect(el("#server-tip")).toBeHidden();
  await click(".mcp-indicator");
  await shot("settings");
  await click(".preferences .segments button:nth-child(2)");
  await shot("updates");
  await click(".preferences .segments button:last-child");
  await el(".integrations").waitFor();
  await expect(el(".sync-option .switch-row")).toHaveAttribute("aria-checked","false");
  await click(".sync-option .switch-row");
  await el("dialog.sync-review").waitFor();
  await p.keyboard.press("Escape");
  assert.equal((await invoke("get_settings")).syncHarnessSkills,false);
  const detected = await invoke("detect_browsers");
  console.log("Detected browsers", detected.map(b => b.name + "/" + b.engine));
  assert.equal(detected.length,new Set(detected.map(b=>b.id)).size);
  await shot("integrations");
  for (const [family,folder] of [["chromium","Chrome"],["firefox","Firefox"]]) {
    const target = await invoke("prepare_extension",{engine:family});
    assert.ok(target.startsWith(root));
    const directory = family === "chromium" ? target : resolve(target,"..");
    for (const file of ["content.js","button.css","icon-32.png","icon-128.png","manifest.json"]) {
      const expected = readFileSync(join("dist-extensions",folder,file));
      const actual = readFileSync(join(directory,file));
      if (file==="manifest.json") assert.deepEqual(JSON.parse(actual),JSON.parse(expected));
      else assert.ok(actual.equals(expected));
    }
    const candidate = detected.find(b => b.engine === family);
    if (candidate) {
      await p.locator(".browser-item").filter({hasText:candidate.name}).first().locator("button").click();
      await el(".extension-guide").waitFor();
      await expect(el(".extension-guide .copy-line")).toContainText(candidate.page);
      await shot("extension-"+family);
      await p.keyboard.press("Escape");
    }
  }
  await click(".github-account .btn");
  await shot("account");
  await el(".github-connect input").fill("invalid");
  await click(".github-connect [type=submit]");
  await expect(el(".github-connect input")).toHaveValue("");
  await expect(el(".github-connect [role=alert]")).toBeVisible();
  assert.equal((await invoke("github_account")).linked,false);
  await p.keyboard.press("Escape");
  await click(".language-menu summary");
  await shot("flags");
  for (const language of ["en", "de", "zh-Hans", "zh-Hant", "ja", "ko", "fr"]) {
    if (language !== "en") await click(".language-menu summary");
    await p.locator('.language-options label:has(input[value="' + language + '"])').click();
    await expect(p.locator("html")).toHaveAttribute("lang", language);
    assert.equal((await invoke("get_settings")).language, language);
  }
  console.log("Language selection and native persistence passed for all seven locales");
  await home();
  await click(".stat");
  await expect(p.locator(".chart-bars button")).toHaveCount(7);
  const counters = JSON.parse(readFileSync(join(root, "metrics.json"), "utf8"));
  assert.equal(Object.values(counters.daily)[0].search.calls, 1);
  assert.ok(counters.savedTokens > 0);
  assert.equal(counters.savedByModel["claude-sonnet-4-6"], counters.savedTokens);
  const usd = (n) => n.toLocaleString("fr", {style:"currency",currency:"USD",currencyDisplay:"narrowSymbol",
    maximumFractionDigits:n > 0 && n < 0.01 ? 6 : 2});
  await expect(el(".api-savings strong")).toContainText(usd(counters.savedTokens * 3 / 1e6));
  await expect(el(".api-savings small")).toContainText("Claude Sonnet 4.6");
  // Calendar and boundary fixtures are confined to the disposable test profile.
  const day = (offset) => {
    const d = new Date();
    d.setDate(d.getDate() - offset);
    return [d.getFullYear(), d.getMonth()+1, d.getDate()].map(n => String(n).padStart(2, "0")).join("-");
  };
  const sampleDays = [3, 5, 0, 7, 4, 9, 6, 8, 2, 1];
  for (const [i, calls] of sampleDays.entries()) {
    if (!calls) continue;
    const savedTokens = calls * 9000;
    const consumedTokens = calls * 400;
    const tool = i % 2 ? "read" : "execute";
    counters.daily[day(i)] ??= {};
    counters.daily[day(i)][tool] = { calls, savedTokens, consumedTokens };
    counters.totalCalls += calls;
    counters[tool+"Calls"] += calls;
    counters.consumedTokens += consumedTokens;
    counters.baselineTokens += consumedTokens + savedTokens;
    counters.savedTokens += savedTokens;
  }
  writeFileSync(join(root, "metrics.json"), JSON.stringify(counters));
  await click(".activity header button");
  await expect(el(".chart-heading small")).toContainText("35");
  await el(".chart-bars button").focus();
  await p.keyboard.press("ArrowRight");
  await expect(p.locator(".chart-bars button").nth(1)).toHaveAttribute("aria-pressed","true");
  const known = counters.savedByModel["claude-sonnet-4-6"];
  const reference = counters.savedTokens - known;
  await expect(el(".api-savings strong")).toContainText(usd((known * 3 + reference * 8) / 1e6));
  await shot("activity");
  await click(".api-savings");
  await el(".api-rate select").selectOption("custom");
  await el(".api-rate input").fill("-1");
  await expect(el(".api-rate .primary")).toBeDisabled();
  await el(".api-rate input").fill("2,5");
  await shot("api-rate");
  await click(".api-rate .primary");
  await expect(el(".api-savings strong")).toContainText(usd((known * 3 + reference * 2.5) / 1e6));
  await expect(el(".activity-stats strong")).toContainText(usd((known * 3 + 34 * 9000 * 2.5) / 1e6));
  const consumed = counters.consumedByModel["claude-sonnet-4-6"];
  const withCost = (consumed * 3 + 34 * 400 * 2.5) / 1e6;
  const fullCost = withCost + (known * 3 + 34 * 9000 * 2.5) / 1e6;
  await expect(p.locator(".compare-cost b").nth(0)).toHaveText(usd(fullCost));
  await expect(p.locator(".compare-cost b").nth(1)).toHaveText(usd(withCost));
  await click(".daily-trend .segments button:last-child");
  await expect(el(".daily-trend h3")).toContainText("Coût API");
  await expect(p.locator(".trend-lines path")).toHaveCount(4);
  await expect(p.locator(".usage-breakdown tbody tr")).toHaveCount(2);
  await button("Jour").click();
  await expect(p.locator(".usage-breakdown tbody tr")).toHaveCount(6);
  await shot("daily-cost");
  await button("Outils MCP").click();
  const toolRows = p.locator(".tool-breakdown:not(.tool-labels)");
  await expect(toolRows).toHaveCount(6);
  await expect(toolRows.filter({ hasText: "resolve" })).toHaveCount(1);
  console.log("Prices with and without Skeel, USD chart and model/day/tool breakdowns passed");
  assert.equal((await invoke("get_settings")).apiInputPrice, 2.5);
  await home();
  await expect(el(".home-cost")).toContainText(usd((known * 3 + reference * 2.5) / 1e6));
  await click(".stat");
  await expect(el(".api-savings small")).toContainText("Tarif personnalisé");
  console.log("Model metadata, mixed costs, reference price, fractional USD and saved custom rate passed");
  for (const range of [30, 90, 7]) {
    await p.locator(".savings-chart .segments button").nth([7,30,90].indexOf(range)).click();
    await expect(p.locator(".chart-bars button")).toHaveCount(range);
    await expect(el(".chart-heading small")).toContainText(range === 7 ? "35" : "46");
  }
  await click(".metrics footer .btn");
  await click(".metrics .destructive");
  await expect(el(".chart-empty")).toBeVisible();
  assert.equal((await invoke("get_token_metrics")).totalCalls, 0);
  console.log("Daily MCP totals, 7/30/90 days, keyboard selection and reset passed");
  await home();
  await click(".shortcuts .primary");
  await el(".catalog-entry").waitFor();
  await shot("catalog");
  await el(".search-box input").fill("react");
  await expect(el(".catalog-entry h3")).toContainText("react");
  await home();
  await click(".shortcuts .home-item");
  await el(".version-row").waitFor();
  await shot("versions");
  await home();
  await click(".shortcuts .home-item:nth-child(3)");
  await el(".copy-list article").waitFor();
  await shot("copies");
  await home();
  await click(".shortcuts .home-item:nth-child(4)");
  await shot("import");
  await click(".topnav nav button:nth-child(2)");
  await el(".reader-meta").waitFor();
  await shot("skills");
  await click(".topnav nav button:nth-child(3)");
  await shot("editors");
  await click(".topnav nav button:nth-child(4)");
  await shot("playground");
  const countersBeforePreview = readFileSync(join(root, "metrics.json"), "utf8");
  await p.locator(".play-tools").getByText("resolve", { exact: true }).click();
  await el(".play-form textarea").fill("review-example\nunit-example\nreview-example");
  await click(".play-tools button[type=submit]");
  const resolutionOutput = el(".play-output .result pre");
  await expect(resolutionOutput).toContainText("matches");
  const [manifest, ...bodies] = JSON.parse(await resolutionOutput.innerText());
  assert.deepEqual(JSON.parse(manifest), {
    matches: ["review-example", "unit-example", "review-example"],
    files: ["review-example", "unit-example"],
  });
  assert.deepEqual(bodies, ["review-example", "unit-example"].map(slug =>
    readFileSync(join(skills, slug, "SKILL.md"), "utf8")));
  assert.equal(readFileSync(join(root, "metrics.json"), "utf8"), countersBeforePreview);
  console.log("Tauri resolution, deduplication, intact files and unchanged model metrics passed");
  await home();
  const max = () => invoke("plugin:window|is_maximized", { label: "main" });
  const min = () => invoke("plugin:window|is_minimized", { label: "main" });
  const visible = () => invoke("plugin:window|is_visible", { label: "main" });
  const second = async (url, raw = false) => {
    const arg = url ? [raw ? "skeel://install?url=" + encodeURIComponent(url) : shellLink(url)] : [];
    const proc = cmd(arg);
    try {
      await expect.poll(() => proc.exitCode).toBe(0);
    } finally {
      if (proc.exitCode === null) proc.kill();
    }
    await expect.poll(visible).toBe(true);
    await expect.poll(min).toBe(false);
  };
  if (await max()) await button("Restaurer").click();
  await button("Agrandir").click();
  await expect.poll(max).toBe(true);
  await button("Restaurer").click();
  await expect.poll(max).toBe(false);
  await button("Réduire").click();
  await expect.poll(min).toBe(true);
  await second();
  console.log("Native maximize, restore and minimize passed");
  await button("Fermer").click();
  await expect.poll(visible).toBe(false);
  const response = await fetch(status.httpUrl, {
    method: "POST",
    headers: { "Content-Type": "application/json", Accept: "application/json, text/event-stream" },
    body: example,
  });
  assert.equal(response.status, 200);
  await second("https://github.com/anthropics/skills", true);
  await el(".github-intake").waitFor();
  await shot("github");
  await button("Annuler").click();
  await second("https://github.com/anthropics/skills/tree/main/skills/pdf");
  await expect(el(".github-origin code")).toContainText("skills/pdf");
  await button("Annuler").click();
  assert.equal((await invoke("get_server_status")).skillsCount, status.skillsCount);
  console.log("Close to tray, HTTP continuity, cold focus and GitHub intent cancellation passed");
  if (process.env.SKEEL_LIVE_GITHUB) {
    // All files go to this test's SKEEL_HOME. Never run any downloaded script.
    await home();
    await click(".shortcuts .primary");
    await el(".search-box input").fill("frontend-design");
    await click(".catalog-entry .btn");
    await el(".catalog-entry .installed").waitFor({ timeout: 65000 });
    assert.ok(existsSync(join(skills, "frontend-design", "SKILL.md")));
    assert.equal((await invoke("get_server_status")).skillsCount, status.skillsCount + 1);
    await second("https://github.com/anthropics/skills/tree/main/skills");
    await button("Voir les skills").click();
    await el(".github-choices label").waitFor({ timeout: 65000 });
    await el(".github-intake .search-box input").fill("brand-guidelines");
    await click(".github-choices label");
    await shot("github-choose");
    await click(".github-intake button[type=submit]");
    await el(".github-intake").waitFor({ state: "detached", timeout: 65000 });
    assert.ok(existsSync(join(skills, "brand-guidelines", "SKILL.md")));
    assert.equal((await invoke("get_server_status")).skillsCount, status.skillsCount + 2);
    const tracked = await invoke("skill_versions", { online: false, automatic: false });
    for (const slug of ["frontend-design", "brand-guidelines"]) {
      const entry = tracked.find((s) => s.slug === slug);
      assert.equal(entry.kind, "tracked");
      assert.equal(entry.automatic, false);
      assert.match(entry.revision, /^[0-9a-f]{40}$/);
    }
    await second("https://github.com/anthropics/skills/blob/main/skills/brand-guidelines/SKILL.md");
    await click(".github-intake button[type=submit]");
    await el(".github-intake [role=alert]").waitFor({ timeout: 65000 });
    await button("Annuler").click();
    assert.equal((await invoke("get_server_status")).skillsCount, status.skillsCount + 2);
    console.log("Catalog one-click, repository picker, revision tracking and duplicate protection passed");
    await second("https://github.com/anthropics/skills#skeel-skill=frontend-design");
    await button("Voir les skills").click();
    await expect(el(".github-choices input:checked")).toHaveValue(/skills\/frontend-design$/);
    await button("Annuler").click();

    // Deliberately stale fixture copies in this isolated SKEEL_HOME.
    // Reproduce three historical links to the old, singular repository name.
    const demo = ["mobile-native","pick-ui-library","prototype"];
    const doc = "# Local specimen\n";
    const oid = createHash("sha1").update("blob "+Buffer.byteLength(doc)+"\0"+doc).digest("hex");
    const digest = createHash("sha256").update("SKILL.md\0"+oid+"\n").digest("hex");
    const samplePath = n => join(skills,"smoke-update-"+n);
    for (const [n,skill] of demo.entries()) {
      mkdirSync(samplePath(n));
      writeFileSync(join(samplePath(n),"SKILL.md"),doc);
      writeFileSync(join(samplePath(n),".skeel-meta.json"),JSON.stringify({github:{
        revision:"b".repeat(40),digest,automatic:false,source:{repo:"emilkowalski/skill",branch:"HEAD",path:"skills/"+skill}
      }}));
    }
    if (process.env.SKEEL_TEST_CLI) {
      await click(".preferences-link");
      await click(".preferences .segments button:last-child");
      await click(".github-account .btn");
      await click(".github-connect button[type=button].primary");
      await el(".github-account [role=status]").waitFor({timeout:30000});
      assert.ok((await invoke("github_account")).limit > 60);
      assert.ok(!readFileSync(join(root,"settings.json"),"utf8").includes("github_pat_"));
    }
    try {
      await home();
      await click(".shortcuts .home-item");
      await button("Vérifier maintenant").click();
      const checks = p.locator(".version-row .version-select input");
      await expect(checks).toHaveCount(3,{timeout:60000});
      const all = p.locator(".batch-bar .btn");
      await expect(all).toContainText("Tout mettre à jour (3)");
      await el(".search-box input").fill("smoke-update-0");
      await expect(all).toContainText("(1)");
      await all.click();
      await expect(p.locator(".batch-review li")).toHaveCount(1);
      await p.keyboard.press("Escape");
      await el(".search-box input").fill("");
      await checks.nth(0).check();
      await checks.nth(1).check();
      await expect(all).toContainText("sélection (2)");
      await shot("selection");
      await all.click();
      await expect(p.locator(".batch-review li")).toHaveCount(2);
      await shot("batch-confirm");
      // A file changed between review and submit. The other skill still updates.
      writeFileSync(join(samplePath(0),"SKILL.md"),"# User edit\n");
      await click(".install-modal .primary");
      await expect(el(".update-failures")).toContainText("smoke-update-0",{timeout:60000});
      await expect(p.locator(".version-row").filter({hasText:"smoke-update-0"})).toContainText("modifiés");
      assert.equal(readFileSync(join(samplePath(0),"SKILL.md"),"utf8"),"# User edit\n");
      assert.notEqual(readFileSync(join(samplePath(1),"SKILL.md"),"utf8"),doc);
      assert.equal(readFileSync(join(samplePath(2),"SKILL.md"),"utf8"),doc);
      await shot("batch-result");
      writeFileSync(join(samplePath(0),"SKILL.md"),doc);
      await button("Vérifier maintenant").click();
      await expect(all).toBeEnabled({timeout:60000});
      await expect(all).toContainText("Tout mettre à jour (2)");
      await all.click();
      await click(".install-modal .primary");
      await expect(checks).toHaveCount(0,{timeout:90000});
      for (const n of demo.keys()) {
        const meta = JSON.parse(readFileSync(join(samplePath(n),".skeel-meta.json"))).github;
        assert.ok(meta.backup);
        if (process.env.SKEEL_TEST_CLI) assert.equal(meta.source.repo, "emilkowalski/skills");
        assert.ok(readFileSync(join(samplePath(n),"SKILL.md"),"utf8").includes(demo[n]));
        console.log("Verified", demo[n], meta.source.repo, meta.revision);
        assert.equal(readFileSync(join(root,"backups","smoke-update-"+n,meta.backup,"SKILL.md"),"utf8"),doc);
      }
      console.log("Batch selection, filtering, local edit protection, independent recovery, update all and backups passed");
      if (process.env.SKEEL_TEST_PRIVATE_URL && process.env.SKEEL_TEST_CLI) {
        const slug = "isolated-private-test";
        const target = join(skills, slug, "SKILL.md");
        assert.ok(!existsSync(join(skills,slug)));
        try {
          await click(".topnav nav button:nth-child(2)");
          await button("Installer").click();
          await el(".install-fields input").fill(process.env.SKEEL_TEST_PRIVATE_URL);
          await p.locator(".install-fields input").nth(1).fill(slug);
          await click(".install-modal .primary");
          const picker = el(".github-choices");
          await picker.waitFor({timeout:60000});
          const count = await picker.locator("input").count();
          assert.ok(count > 1);
          await click(".pick-all button");
          await expect(p.locator(".github-choices input:checked")).toHaveCount(count);
          await click(".pick-all button");
          await click(".github-choices label");
          await click(".install-modal .primary");
          await el(".install-modal").waitFor({state:"detached",timeout:120000});
          assert.ok(existsSync(target));
          const rows = await invoke("skill_versions", { online: true, automatic: false });
          assert.equal(rows.find((r) => r.slug === slug)?.state, "current");
          console.log("Authenticated private folder picker, verified install and update check passed",count,"choices");
        } finally {
          if (existsSync(target)) await invoke("uninstall_skill",{skill:slug});
          assert.ok(!existsSync(target));
        }
      }
    } finally {
      if (process.env.SKEEL_TEST_CLI) {
        assert.equal((await invoke("disconnect_github")).linked,false);
        assert.equal((await invoke("github_account")).linked,false);
      }
    }
  }
  if (process.env.SKEEL_LIVE_GITHUB) {
    await button("Fermer").click();
    await expect.poll(visible).toBe(false);
    await second(findSkills);
    await expect(el(".github-origin code")).toContainText("find-skills");
    await shot("incoming");
    await button("Voir les skills").click();
    await expect(el(".github-choices input:checked")).toHaveValue(/\/find-skills$/, {timeout: 65000});
    assert.ok(!existsSync(join(skills, "find-skills")));
    await click(".github-intake button[type=submit]");
    await el(".github-intake").waitFor({state:"detached",timeout:65000});
    assert.ok(existsSync(join(skills, "find-skills", "SKILL.md")));
    console.log("Warm skills.sh handoff, preselection, consent and actual install passed");
  }
  const bundle = join(root, "multi-skill");
  const members = ["bundle-alpha","bundle-bravo","bundle-charlie"];
  for (const [i, name] of members.entries()) {
    const dir = join(bundle, name);
    mkdirSync(join(dir,"references","nested"), {recursive:true});
    writeFileSync(join(dir,"SKILL.md"),"---\nname: " + name + "\nmetadata:\n  author: " + (i === 2 ? "Misc" : "Team Demo") + "\n---\n# Sample");
    writeFileSync(join(dir,"references","nested","guide.md"),"local-" + name);
  }
  await click(".topnav nav button:nth-child(2)");
  await button("Installer").click();
  await el(".install-fields input").fill(bundle);
  await click(".install-modal .primary");
  await expect(p.locator(".github-choices input")).toHaveCount(3);
  await click(".pick-all button");
  await expect(p.locator(".github-choices input:checked")).toHaveCount(3);
  await shot("folder-picker");
  await click(".install-modal .primary");
  await el(".install-modal").waitFor({state:"detached"});
  for (const name of members) assert.equal(readFileSync(join(skills,name,"references","nested","guide.md"),"utf8"),"local-"+name);
  const collection = el(".collection-filter select");
  if (process.env.SKEEL_LIVE_GITHUB) {
    await collection.selectOption("repo:anthropics/skills");
    await expect(p.locator(".skill-row")).toHaveCount(2);
  }
  await collection.selectOption("author:team demo");
  await expect(p.locator(".skill-row")).toHaveCount(2);
  await button("Créer une collection").click();
  await el(".collection-editor .field input").fill("Studio");
  await shot("collection");
  await click(".collection-editor .primary");
  await expect(collection).toHaveValue("custom:studio");
  await expect(p.locator(".skill-row")).toHaveCount(2);
  assert.deepEqual([...(await invoke("get_settings")).collections[0].slugs].sort(),members.slice(0,2));
  await button("Modifier la collection").click();
  await el(".collection-editor .field input").fill("Guides");
  await p.locator(".collection-editor label").filter({hasText:members[2]}).click();
  await click(".collection-editor .primary");
  await expect(collection).toHaveValue("custom:guides");
  await expect(p.locator(".skill-row")).toHaveCount(3);
  await shot("collection-filter");
  const mainSize = Math.ceil(Array.from(readFileSync(join(skills,members[0],"SKILL.md"),"utf8")).length / 4);
  await expect(el(".skill-weight b")).toHaveText("≈ " + mainSize + " tokens");
  await button("references/").click();
  await click(".references .row button");
  const referenceSize = Math.ceil(("local-" + members[0]).length / 4);
  await expect(el(".file-cost")).toContainText("≈ " + referenceSize + " tokens");
  await shot("reference-size");
  console.log("Library and open reference token estimates verified separately");
  await button("Modifier la collection").click();
  await button("Supprimer la collection").click();
  await click(".collection-editor .destructive");
  await expect(collection).toHaveValue("");
  assert.equal((await invoke("get_settings")).collections.length,0);
  for (const name of members) assert.ok(existsSync(join(skills,name,"SKILL.md")));
  console.log("Bulk install, nested references, automatic groups, create, filter, edit and delete without removing skills passed");
  const persisted = JSON.parse(readFileSync(join(root, "settings.json"), "utf8"));
  assert.equal(persisted.port, http);
  assert.equal(persisted.language, "fr");
  console.log("Frontend errors", errors);
  assert.equal(errors.length, 0);
} catch (error) {
  if (p) {
    console.log(
      "Test page",
      p.url(),
      (
        await p
          .locator("body")
          .innerText()
          .catch(() => "")
      ).slice(0, 420),
    );
    await p.screenshot({ path: join(root, "failure.png"), timeout: 3000 }).catch(() => {});
  }
  throw error;
} finally {
  if (browser) await browser.close().catch(() => {});
  if (app.exitCode === null) app.kill();
}
