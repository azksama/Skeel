// Exercise the exact public files in memory, without a server or a remote API.
import { chromium } from "@playwright/test";
import assert from "node:assert/strict";
import { resolve, sep, join } from "node:path";
import { mkdirSync } from "node:fs";

const root = resolve("site");
const shots = process.env.SKEEL_UI_SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const browser = await chromium.launch();
const problems = [];
let scenarios = 0;
try {
  for (const [platform, width] of [["Win32",1440], ["MacIntel",1280], ["iPhone",390], ["Android",360]]) {
    const page = await browser.newPage({ viewport: {width, height: 900}, reducedMotion: "reduce" });
    await page.addInitScript((os) => {
      Object.defineProperty(navigator, "platform", { get: () => os });
      Object.defineProperty(navigator, "userAgentData", { get: () => undefined });
    }, platform);
    page.on("pageerror", e => problems.push(e.message));
    await page.route("**/*", route => {
      const url = new URL(route.request().url());
      const file = resolve(root, "." + (url.pathname === "/" ? "/index.html" : url.pathname));
      if (url.origin !== "https://skeel.test" || !file.startsWith(root + sep)) {
        problems.push(url.href);
        return route.abort();
      }
      return route.fulfill({ path: file });
    });
    for (const lang of ["fr","en","de","zh-Hans","zh-Hant","ja","ko"]) {
      await page.goto("https://skeel.test/?lang=" + lang);
      await page.evaluate(() => document.fonts.ready);
      const issues = await page.evaluate(() => {
        const bad = [];
        for (const el of document.querySelectorAll("html, .downloads, .downloads a, .portable")) {
          if (el.scrollWidth > el.clientWidth + 2 && el.clientWidth) bad.push(el.className || el.localName);
        }
        if ([...document.querySelectorAll("[data-i18n]")].some(el => !el.textContent.trim())) bad.push("translation");
        return bad;
      });
      if (issues.length) problems.push([lang, width, ...issues]);
      assert.equal(await page.locator("html").getAttribute("lang"),lang);
      assert.equal(await page.locator(".downloads .cta").getAttribute("id"), platform === "MacIntel" ? "download-mac" : "download");
      assert.equal(await page.locator('a[href*="/releases/latest/download/"]').count(),5);
      assert.equal(await page.locator("#skill-select option").count(),20);
      if (shots && ["fr","de"].includes(lang)) await page.screenshot({path:join(shots, "site-"+lang+"-"+width+".png")});
      const before = await page.locator("#used").textContent();
      await page.locator("#skill-select").selectOption({index: 3}, { force: true });
      assert.notEqual(await page.locator("#used").textContent(),before);
      assert.equal(new URL(page.url()).searchParams.get("skill"), await page.locator("#skill-select").inputValue());
      scenarios++;
    }
    await page.close();
  }
} finally {
  await browser.close();
}
console.log(scenarios, "website cases checked");
assert.deepEqual(problems, []);
