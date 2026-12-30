// Load the bundled UI in memory. All editor connections and imports use the browser fixture.
import { chromium, expect } from "@playwright/test";
import { strict as assert } from "node:assert";
import { resolve, sep, join } from "node:path";
import { mkdirSync } from "node:fs";

const root = resolve("dist");
const out = process.env.SKEEL_UI_SHOTS;
if (out) mkdirSync(out, { recursive: true });
const langs = (process.env.SKEEL_LANGS || "fr en de zh-Hans zh-Hant ja ko").split(" ");
const sizes = [
  { width: 940, height: 640 },
  { width: 1200, height: 760 },
];
const errors = new Set();
let count = 0;
const browser = await chromium.launch();
async function exercise(lang, viewport) {
  const page = await browser.newPage({ viewport, reducedMotion: "reduce" });
  page.setDefaultTimeout(4500);
  const scope = lang + "-" + viewport.width;
  const report = (msg) => errors.add(scope + " " + msg);
  page.on("pageerror", (e) => report(e.message));
  await page.route("**/*", (route) => {
    const url = new URL(route.request().url());
    const path = resolve(root, "." + (url.pathname === "/" ? "/index.html" : url.pathname));
    if (url.origin !== "https://skeel.test" || !path.startsWith(root + sep)) return route.abort();
    return route.fulfill({ path });
  });
  const click = (sel) => page.locator(sel).first().click();
  const shot = async (label) => {
    if (out) await page.screenshot({ path: join(out, scope + "-" + label + ".png") });
  };
  const screen = async (label, selector) => {
    if (selector) await page.locator(selector).first().waitFor();
    await page.evaluate(async () => {
      await document.fonts.ready;
      await Promise.all([...document.images].map((img) => img.decode().catch(() => {})));
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    });
    const violations = await page.evaluate(() => {
      const found = [];
      const seen = new Set();
      for (const img of document.images) if (!img.naturalWidth) seen.add("broken image " + img.src);
      for (const el of document.querySelectorAll(
        "body,main,aside,section,header,footer,nav,h1,h2,h3,h4,label,button,summary,fieldset,.language-options,.row,.stat strong,.editor-item,.topnav,.steps,.filter-choices",
      )) {
        const r = el.getBoundingClientRect();
        if (!r.width || !r.height || !el.clientWidth) continue;
        const style = getComputedStyle(el);
        const key = el.localName + "." + el.className.toString().slice(0, 40);
        // The MCP status uses a positioned tooltip, whose bounds are checked on hover.
        if (
          el.scrollWidth > el.clientWidth + 2 &&
          !["auto", "scroll"].includes(style.overflowX) &&
          style.textOverflow !== "ellipsis" &&
          !el.matches(".sr-only,.mcp-indicator")
        ) {
          if (!seen.has(key))
            found.push(
              key +
                " +" +
                (el.scrollWidth - el.clientWidth) +
                "px " +
                el.innerText.slice(0, 40).replace(/\s+/g, " "),
            );
          seen.add(key);
        }
        if (
          el.matches("nav button,.preferences-link,.wizard-footer button,.window-titlebar button") &&
          (r.x < 0 || r.right > innerWidth + 1 || r.y < 0 || r.bottom > innerHeight + 1)
        )
          found.push(key + " outside viewport");
      }
      return found.concat([...seen].filter((x) => x.startsWith("broken image")));
    });
    for (const v of violations) report(label + " " + v);
    if (process.env.SKEEL_AXE) {
      if (!(await page.evaluate(() => !!window.axe)))
        await page.addScriptTag({ path: process.env.SKEEL_AXE });
      const a11y = await page.evaluate(async () => {
        const { violations } = await window.axe.run({
          runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"] },
        });
        return violations.flatMap((v) =>
          v.nodes
            .slice(0, 2)
            .map((n) => v.id + " " + n.target.join(" ") + " " + n.failureSummary.slice(0, 180)),
        );
      });
      for (const v of a11y) report(label + " " + v);
    }
    await shot(label);
    count++;
  };
  try {
    await page.goto("https://skeel.test/");
    await expect(page.locator(".language-options img")).toHaveCount(7);
    await click('.language-options label:has(input[value="' + lang + '"])');
    await expect(page.locator("html")).toHaveAttribute("lang", lang);
    await screen("welcome", ".step-1");
    for (const step of [2, 3, 4, 5]) {
      await click(".wizard-footer .primary");
      await screen("step-" + step, ".step-" + step);
      if (step === 4) {
        const toggle = page.locator(".sync-option .switch-row");
        await expect(toggle).toHaveAttribute("aria-checked", "false");
        await toggle.click();
        await screen("confirm-sync", ".sync-review");
        await page.keyboard.press("Escape");
        await expect(toggle).toHaveAttribute("aria-checked", "false");
        await toggle.click();
        await click(".sync-review .primary");
        await expect(toggle).toHaveAttribute("aria-checked", "true");
        await click(".github-account .btn");
        await screen("connect", ".github-connect");
        await page.keyboard.press("Escape");
        await expect(page.locator(".browser-extensions details .browser-item")).toHaveCount(2);
      }
    }
    await click(".wizard-footer .primary");
    const home = () => click(".brand-link");
    await screen("home", ".shortcuts");
    await expect(page.locator(".topnav nav button")).toHaveCount(4);
    await expect(page.locator("#server-tip")).toBeHidden();
    await expect(page.locator(".mcp-indicator")).toHaveText("", { useInnerText: true });
    await page.locator(".mcp-indicator").hover();
    await expect(page.locator("#server-tip")).toBeVisible();
    await expect(page.locator("#server-tip")).toBeInViewport({ ratio: 1 });
    await page.keyboard.press("Escape");
    await expect(page.locator("#server-tip")).toBeHidden();
    await click(".stat");
    await screen("activity", ".metrics");
    await click(".api-savings");
    await screen("api-rate", ".api-rate select");
    await page.locator(".api-rate select").selectOption("custom");
    await page.locator(".api-rate input").fill("0");
    await screen("custom-rate", ".api-rate input");
    await click(".api-rate .primary");
    await expect(page.locator(".api-rate")).not.toBeVisible();
    await home();
    await click(".shortcuts .primary");
    await screen("catalog", ".catalog-entry");
    await home();
    await click(".shortcuts .home-item");
    await screen("versions", ".versions-list");
    await home();
    await click(".shortcuts .home-item:nth-child(3)");
    await screen("copies", ".collection");
    await home();
    await click(".shortcuts .home-item:nth-child(4)");
    await screen("import");
    for (const [i, name] of ["skills", "editors", "playground"].entries()) {
      await click(".topnav nav button:nth-child(" + (i + 2) + ")");
      await screen(name, i === 0 ? ".reader-meta" : i === 1 ? ".editor-item" : null);
      if (name === "skills") {
        await click(".collection-filter button:last-child");
        await screen("collection", ".collection-editor");
        await page.keyboard.press("Escape");
      }
      if (name === "playground") {
        await page.locator(".play-tools").getByText("resolve", { exact: true }).click();
        const queries = page.locator(".play-form textarea");
        const submit = page.locator(".play-tools button[type=submit]");
        await queries.fill(Array(9).fill("unknown").join("\n"));
        await expect(submit).toBeDisabled();
        await queries.fill("no-skill-xt89\nno-skill-fk73");
        await submit.click();
        await expect(page.locator(".play-output .result")).toContainText("matches");
        await screen("resolve", ".play-form textarea");
      }
      if (name === "editors") {
        assert.ok(await page.locator(".editor-item img.editor-icon").count());
        for (const tab of [0, 1]) {
          if (tab) await page.locator(".editor-rail").getByText("T3 Code", { exact: true }).click();
          const prompt = await page.locator(".editor-rail pre.instructions").innerText();
          assert.match(prompt, /tools\/list.*ping/);
          assert.ok(prompt.includes('{"limit":1,"budget":24}'));
          assert.ok(!prompt.includes('{"query":""}'));
        }
      }
    }
    await click(".preferences-link");
    await screen("settings", ".preferences");
    const httpPolicy = page.locator(".settings-main > form .switch-row");
    await expect(httpPolicy).toHaveAttribute("aria-checked", "false");
    await httpPolicy.click();
    await expect(httpPolicy).toHaveAttribute("aria-checked", "true");
    await click(".settings-main > form button[type=submit]");
    await click(".preferences-link");
    await expect(httpPolicy).toHaveAttribute("aria-checked", "true");
    const profile = page.locator(".project-profiles");
    await profile.locator("summary").click();
    await profile.locator("[name=project]").fill("preview-game");
    await profile.locator("[name=technologies]").fill("Unity, C#");
    const preferences = profile.locator(".switch-row");
    await expect(preferences).toHaveCount(3);
    for (const toggle of await preferences.all()) {
      await expect(toggle).toHaveAttribute("aria-checked","false");
      await toggle.click();
    }
    await profile.locator("button[type=submit]").click();
    await expect(profile.locator("select")).toHaveValue("preview-game");
    await expect(preferences.first()).toHaveAttribute("aria-checked", "true");
    await profile.locator("select").selectOption("");
    await profile.locator("select").selectOption("preview-game");
    await expect(profile.locator("[name=technologies]")).toHaveValue("Unity, C#");
    for (const toggle of await preferences.all()) await expect(toggle).toHaveAttribute("aria-checked","true");
    await profile.locator("summary").click();
    await click(".language-menu summary");
    await expect(page.locator(".language-menu input:checked")).toHaveValue(lang);
    await page.locator(".language-menu input").last().scrollIntoViewIfNeeded();
    await screen("flags", ".language-menu[open]");
    await page.keyboard.press("Escape");
    await click(".preferences .segments button:nth-child(2)");
    await screen("updates");
    await click(".preferences .segments button:last-child");
    await screen("integrations", ".integrations");
    await expect(page.locator(".sync-option .switch-row")).toHaveAttribute("aria-checked", "true");
    await click(".sync-option .switch-row");
    await expect(page.locator(".sync-option .switch-row")).toHaveAttribute("aria-checked", "false");
    await home();
    await page.reload();
    await expect(page.locator("html")).toHaveAttribute("lang", lang);
    await page.locator(".shortcuts").waitFor();
    console.log(scope, "OK");
  } catch (e) {
    await shot("failure");
    console.error(scope, (await page.locator("body").innerText()).slice(0, 450));
    throw e;
  } finally {
    await page.close();
  }
}
try {
  for (const lang of langs) await Promise.all(sizes.map((s) => exercise(lang, s)));
} finally {
  await browser.close();
}
for (const issue of errors) console.log(issue);
console.log(count, "screens,", errors.size, "issues");
assert.equal(errors.size, 0);
