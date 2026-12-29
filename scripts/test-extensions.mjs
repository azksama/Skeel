import { chromium, firefox, expect } from "@playwright/test";
import { resolve, join } from "node:path";
import { pathToFileURL } from "node:url";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

const root = resolve("dist-extensions");
const selector = "#skeel-github-install";
// Production routes and published GitHub targets. Fixtures never run website scripts.
const directories = [
  [
    "www.skills.sh",
    "/vercel-labs/skills/find-skills",
    "https://github.com/vercel-labs/skills",
    "https://github.com/vercel-labs/skills#skeel-skill=find-skills",
    "find-skills",
  ],
  [
    "skills.sh",
    "/anthropics/skills/frontend-design",
    "https://github.com/anthropics/skills",
    "https://github.com/anthropics/skills#skeel-skill=frontend-design",
    "frontend-design",
  ],
  [
    "awesome-copilot.github.com",
    "/skill/3d-printing/",
    "https://github.com/github/awesome-copilot/tree/main/skills/3d-printing",
  ],
  [
    "skillsmp.com",
    "/creators/anthropics/skills/skills-frontend-design",
    "https://github.com/anthropics/skills/blob/main/skills/frontend-design/SKILL.md",
    "https://github.com/anthropics/skills/tree/main/skills/frontend-design",
  ],
  [
    "lobehub.com",
    "/skills/anthropics-skills-pptx",
    "https://github.com/anthropics/skills/tree/main/skills/pptx",
  ],
  [
    "www.skillsdirectory.com",
    "/skills/obra-test-driven-development",
    "https://github.com/obra/superpowers/blob/main/skills/test-driven-development/SKILL.md",
    "https://github.com/obra/superpowers/tree/main/skills/test-driven-development",
  ],
  [
    "www.skillhub.club",
    "/skills/anthropics-skills-mcp-builder",
    "https://github.com/anthropics/skills#skills~mcp-builder",
    "https://github.com/anthropics/skills#skeel-skill=mcp-builder",
    "mcp-builder",
  ],
  [
    "skillsllm.com",
    "/skill/rea",
    "https://github.com/morluto/rea",
    "https://github.com/morluto/rea#skeel-skill=rea",
    "rea",
  ],
  [
    "www.skillskit.dev",
    "/skills/code-review/",
    "https://github.com/tahirraufkeeyu/software-development-agent-stack--sdas/blob/main/departments/developers/skills/code-review/SKILL.md",
    "https://github.com/tahirraufkeeyu/software-development-agent-stack--sdas/tree/main/departments/developers/skills/code-review",
  ],
  [
    "skills.rest",
    "/skill/test-driven-development-obra",
    "https://github.com/obra/superpowers/tree/main/skills/test-driven-development",
  ],
];
const directoryHtml = ([host, , source, , title]) =>
  "<!doctype html><main><h1>" +
  (title || "Demo") +
  '</h1><div style="margin-top:110px"><div class="uppercase"><span>Installs</span></div>' +
  '<a href="' +
  source +
  '">View on GitHub</a></div></main>';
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
  assert.deepEqual(manifest.content_scripts[0].matches, [
    "https://github.com/*",
    ...directories.map(([host]) => "https://" + host + "/*"),
  ]);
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
    let p = await context.newPage();
    let button = p.locator(selector);
    await p.route("**/*", (route) => {
      const url = new URL(route.request().url());
      const item = directories.find(([host, path]) => host === url.hostname && path === url.pathname);
      return route.fulfill({
        contentType: "text/html",
        body: item ? directoryHtml(item) : html(url.href.includes("private-skills")),
      });
    });
    const check = async (url) => {
      await p.goto(url);
      await expect(button).toHaveCount(1);
      await expect(button).toHaveAttribute("href", "skeel://install?url=" + encodeURIComponent(url));
      const lang = await p.evaluate(() => navigator.language);
      await expect(button).toHaveText(lang.startsWith("fr") ? "Ajouter à Skeel" : "Add to Skeel");
      await expect(button).toHaveAttribute("title", /^(Vérifier dans Skeel|Review in Skeel)/);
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
    const expectInstall = async (target) => {
      await expect(button).toHaveCount(1);
      await expect(button).toHaveAttribute("href", "skeel://install?url=" + encodeURIComponent(target));
    };
    const placement = async () => {
      const heading = p
        .locator("main span")
        .filter({ hasText: /^Installs$/i })
        .first();
      const ctr = await button.boundingBox();
      const stats = await heading.boundingBox();
      assert.ok(
        ctr &&
          stats &&
          Math.abs(ctr.x - stats.x) < 3 &&
          stats.y >= ctr.y + ctr.height &&
          stats.y - ctr.y - ctr.height < 50,
        "Expected the button just above Installs " + JSON.stringify({ ctr, stats }),
      );
    };
    for (const [host, path, source, target] of directories) {
      await p.goto("https://" + host + path);
      await expectInstall(target || source);
      if (host.endsWith("skills.sh")) {
        await placement();
        await p.locator("main h1").evaluate((h) => {
          h.textContent = "A different skill";
        });
        await expect(button).toHaveCount(0);
      } else if (host === "www.skillsdirectory.com") {
        await p.locator("main").evaluate((m) => {
          m.insertAdjacentHTML(
            "beforeend",
            '<a href="https://github.com/other/example/tree/main/something">unrelated</a>',
          );
        });
        await expect(button).toHaveCount(0);
      }
    }
    console.log(kind, "directory fixtures passed", directories.length);
    // Exercise every translation and preference fallback in a fresh document.
    for (const [languages, expected] of [
      [["fr-CA"], "Ajouter à Skeel"],
      [["en-GB"], "Add to Skeel"],
      [["de-AT"], "Zu Skeel hinzufügen"],
      [["zh-CN"], "添加到 Skeel"],
      [["zh-Hant-HK"], "加入 Skeel"],
      [["ja"], "Skeel に追加"],
      [["ko-KR"], "Skeel에 추가"],
      [["it", "fr"], "Ajouter à Skeel"],
      [["it"], "Add to Skeel"],
    ]) {
      const probe = await context.newPage();
      await probe.route("https://www.skills.sh/**", (r) =>
        r.fulfill({ contentType: "text/html", body: directoryHtml(directories[0]) }),
      );
      await probe.goto("https://www.skills.sh/vercel-labs/skills/find-skills");
      await probe.evaluate((languages) => {
        Object.defineProperty(navigator, "languages", { value: languages });
        document.querySelector("#skeel-github-install")?.remove();
      }, languages);
      await probe.addScriptTag({ path: join(pkg, "content.js") });
      await expect(probe.locator(selector).last()).toHaveText(expected);
      await probe.close();
    }
    console.log(kind, "seven languages and fallback passed");
    if (process.env.SKEEL_LIVE_DIRECTORIES) {
      await p.unrouteAll();
      await p.setViewportSize({ width: 1696, height: 1006 });
      for (const [host, path, source, target] of directories) {
        if (host === "skills.sh" || host === "skillsmp.com") continue;
        await p.close();
        p = await context.newPage();
        button = p.locator(selector);
        await p.setViewportSize({ width: 1696, height: 1006 });
        const response = await p.goto("https://" + host + path, {
          waitUntil: "domcontentloaded",
          timeout: 35000,
        });
        assert.equal(response.status(), 200, host);
        await expectInstall(target || source);
        if (host === "www.skills.sh") {
          for (const width of [1696, 1160, 660]) {
            await p.setViewportSize({ width, height: 1006 });
            await p.evaluate(() => document.fonts.ready);
            await p.waitForTimeout(500);
            await placement();
            if (process.env.SKEEL_SCREENSHOTS)
              await p.screenshot({
                path: join(process.env.SKEEL_SCREENSHOTS, kind + "-skills-" + width + ".png"),
              });
          }
        }
        console.log(kind, host, "live link verified");
      }
    }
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
