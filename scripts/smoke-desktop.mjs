// Run a packaged development specimen against disposable local state.
import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync, cpSync, lstatSync } from "node:fs";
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
  params: { name: "search", arguments: { query: "accessibility", limit: 2 } },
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
const app = cmd();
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
  await click(".preferences .segments button:last-child");
  await shot("updates");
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
  await el(".metrics").waitFor();
  await shot("activity");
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
  await home();
  const max = () => invoke("plugin:window|is_maximized", { label: "main" });
  const min = () => invoke("plugin:window|is_minimized", { label: "main" });
  const visible = () => invoke("plugin:window|is_visible", { label: "main" });
  const second = async (url) => {
    const arg = url ? ["skeel://install?url=" + encodeURIComponent(url)] : [];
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
  await second("https://github.com/anthropics/skills");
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
  }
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
