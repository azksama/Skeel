import { chromium, firefox, expect } from "@playwright/test";
import { resolve, join } from "node:path";
import { pathToFileURL } from "node:url";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

const root = resolve("dist-extensions");
const selector = "#skeel-github-install";
const base = "https://github.com/acme/agent-skills";
const folder = base + "/tree/main/skills/writing";
const file = base + "/blob/main/skills/writing/SKILL.md";
const html = (privateRepo = false) =>
  '<!doctype html><html lang="en"><head><meta name="octolytics-dimension-repository_public" content="' +
  !privateRepo +
  '"></head><body><main><div class="file-navigation"></div></main></body></html>';
const freePort = () =>
  new Promise((resolve, reject) => {
    const server = createServer();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });

async function run(kind) {
  const pkg = join(root, kind);
  const manifest = JSON.parse(readFileSync(join(pkg, "manifest.json"), "utf8"));
  assert.deepEqual(manifest.content_scripts[0].matches, ["https://github.com/*"]);
  assert.ok(!manifest.permissions && !manifest.host_permissions);
  let browser, context, remote;
  try {
    if (kind === "Chrome") {
      context = await chromium.launchPersistentContext("", {
        headless: true,
        channel: "chromium",
        locale: "fr-FR",
        args: ["--disable-extensions-except=" + pkg, "--load-extension=" + pkg],
      });
    } else {
      // web-ext's temporary installation, strictly inside a new Playwright profile.
      const port = await freePort();
      browser = await firefox.launch({
        headless: true,
        args: ["-start-debugger-server", String(port)],
        firefoxUserPrefs: {
          "devtools.debugger.remote-enabled": true,
          "devtools.debugger.prompt-connection": false,
          "devtools.debugger.force-local": true,
        },
      });
      const webExt =
        process.env.SKEEL_WEB_EXT || resolve(createRequire(import.meta.url).resolve("web-ext"), "..");
      const api = await import(pathToFileURL(join(webExt, "lib/firefox/remote.js")));
      remote = await api.connectWithMaxRetries({ port, maxRetries: 60 });
      await remote.installTemporaryAddon(pkg, false);
      assert.ok(await remote.getInstalledAddon(manifest.browser_specific_settings.gecko.id));
      context = await browser.newContext({ locale: "fr-FR" });
    }
    const p = await context.newPage();
    const button = p.locator(selector);
    await p.route("**/*", (route) =>
      route.fulfill({
        contentType: "text/html",
        body: html(route.request().url().includes("private-skills")),
      }),
    );
    const check = async (url) => {
      await p.goto(url);
      await expect(button).toHaveCount(1);
      await expect(button).toHaveAttribute("href", "skeel://install?url=" + encodeURIComponent(url));
      await expect(button).toHaveText(/Ajouter à Skeel|Add to Skeel/);
      const rect = await button.boundingBox();
      assert.ok(rect.width > 140 && rect.height >= 32);
    };
    for (const url of [base, folder, file]) await check(url);
    // Don't hand the real protocol to the host. Exercise click and verify the link.
    await p.evaluate(
      (sel) => document.querySelector(sel).addEventListener("click", (e) => e.preventDefault()),
      selector,
    );
    await button.click();
    await expect(button).toHaveText(/Ouvrir Skeel|Open Skeel/);
    await p.evaluate((url) => {
      history.pushState({}, "", url);
      document.dispatchEvent(new Event("turbo:load", { bubbles: true }));
    }, base + "/issues");
    await expect(button).toHaveCount(0);
    for (const url of [
      base + "/pull/3",
      base + "/blob/main/README.md",
      "https://github.com/acme/project",
      "https://github.com/demo/private-skills",
      "https://example.com/acme/skills",
    ]) {
      await p.goto(url);
      await p.waitForTimeout(330);
      await expect(button).toHaveCount(0);
    }
    await p.goto("https://github.com/acme/example");
    await p.evaluate(() => {
      document.querySelector("main").innerHTML = '<a href="/acme/example/blob/main/SKILL.md">SKILL.md</a>';
    });
    await expect(button).toHaveCount(1);
    await p.evaluate(() => {
      document.querySelector("main").innerHTML =
        '<div class="react-directory-header"></div><a href="/acme/example/blob/main/SKILL.md">SKILL.md</a>';
    });
    await expect(p.locator(".react-directory-header " + selector)).toHaveCount(1);
    console.log(
      kind,
      "temporary extension installed, root/folder/file, click, navigation, controls, private and irrelevant pages passed.",
    );
    if (process.env.SKEEL_LIVE_GITHUB) {
      await p.unrouteAll();
      await p.setViewportSize({ width: 1366, height: 840 });
      for (const [i, url] of [
        "https://github.com/anthropics/skills",
        "https://github.com/anthropics/skills/tree/main/skills/frontend-design",
        "https://github.com/anthropics/skills/blob/main/skills/frontend-design/SKILL.md",
      ].entries()) {
        const response = await p.goto(url, { waitUntil: "domcontentloaded" });
        assert.equal(response.status(), 200);
        await expect(button).toBeVisible({ timeout: 11000 });
        await p.waitForTimeout(1100);
        await expect(button).toHaveCount(1);
        await expect(button).toHaveAttribute("href", "skeel://install?url=" + encodeURIComponent(url));
        const layout = await button.evaluate((b) => {
          const rect = b.getBoundingClientRect();
          return {
            parent: b.parentElement.tagName,
            style: b.className,
            x: rect.left,
            y: rect.top,
            right: rect.right,
            page: document.body.scrollWidth,
            client: document.documentElement.clientWidth,
          };
        });
        console.log(kind, i, layout);
        assert.equal(layout.style, "", "Expected the GitHub toolbar");
        assert.ok(layout.right <= layout.client && layout.x >= 0);
        if (process.env.SKEEL_SCREENSHOTS)
          await p.screenshot({ path: join(process.env.SKEEL_SCREENSHOTS, kind + "-github-" + i + ".png") });
      }
    }
  } finally {
    remote?.disconnect();
    await context?.close();
    await browser?.close();
  }
}
for (const kind of process.argv.length > 2 ? process.argv.slice(2) : ["Chrome", "Firefox"]) await run(kind);
