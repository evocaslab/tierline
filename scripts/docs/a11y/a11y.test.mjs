// axe (WCAG 2.0 to 2.2, A and AA) on every page of docs/site, in a real browser, on a phone and a desktop, light and
// dark. A canary page with known faults must fail, so a check that sees nothing cannot pass.

import assert from "node:assert/strict";
import { existsSync, readdirSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { delimiter, extname, join, normalize } from "node:path";
import { after, before, describe, test } from "node:test";
import { fileURLToPath } from "node:url";

import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { chromium } = require("playwright-core");
const axe = require("axe-core");

const SITE = fileURLToPath(new URL("../../../docs/site/", import.meta.url));
const TYPES = { ".html": "text/html", ".css": "text/css", ".js": "text/javascript", ".svg": "image/svg+xml" };
const TAGS = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const SCREENS = [
  { name: "phone", width: 320, height: 700 },
  { name: "desktop", width: 1280, height: 800 },
];

// Google Chrome (CI runners have it) or a chromium on PATH; CHROME_BIN names another.
function browserPath() {
  const names = ["google-chrome", "chromium", "chromium-browser"];
  const onPath = (process.env.PATH ?? "").split(delimiter).flatMap((dir) => names.map((name) => join(dir, name)));
  const found = [process.env.CHROME_BIN, ...onPath].find((path) => path && existsSync(path));
  assert.ok(found, "no Chrome or Chromium: install one or set CHROME_BIN");
  return found;
}

let server;
let browser;
let origin;

before(async () => {
  // As the live host: the site also answers under /tierline/, and a missing address gets 404.html.
  server = createServer(async (request, response) => {
    const asked = normalize(new URL(request.url, "http://site").pathname);
    const path = asked.replace(/^\/tierline\//, "/").replace(/\/$/, "/index.html");
    try {
      const body = await readFile(join(SITE, path));
      response.writeHead(200, { "content-type": TYPES[extname(path)] ?? "application/octet-stream" });
      response.end(body);
    } catch {
      response.writeHead(404, { "content-type": "text/html" }).end(await readFile(join(SITE, "404.html")));
    }
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  origin = `http://127.0.0.1:${server.address().port}`;
  browser = await chromium.launch({ executablePath: browserPath() });
});

after(async () => {
  await browser?.close();
  server?.close();
});

// The page's CSP refuses an injected script, so axe is run through the debugger, which the CSP does not cover.
async function violations(page) {
  await page.evaluate(axe.source);
  const result = await page.evaluate((tags) => globalThis.axe.run({ runOnly: { type: "tag", values: tags } }), TAGS);
  return result.violations.map((v) => `${v.id}: ${v.help} (${v.nodes.map((n) => n.target.join(" ")).join(", ")})`);
}

const pages = readdirSync(SITE).filter((name) => name.endsWith(".html"));

// The four walks over every page are the slow part and share nothing but the browser: each has its own context, so they
// run at once.
describe("every page", { concurrency: true }, () => {
  for (const screen of SCREENS) {
    for (const colorScheme of ["light", "dark"]) {
      test(`no violation, no sideways scroll, no error: ${screen.name}, ${colorScheme}`, async () => {
        const context = await browser.newContext({ viewport: screen, colorScheme, reducedMotion: "reduce" });
        const page = await context.newPage();
        const errors = [];
        page.on("pageerror", (error) => errors.push(error.message));
        page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
        for (const name of pages) {
          await page.goto(`${origin}/${name}`, { waitUntil: "networkidle" });
          assert.deepEqual(await violations(page), [], name);
          const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
          assert.ok(overflow <= 0, `${name} scrolls sideways by ${overflow} px at ${screen.width} px`);
          const current = name === "404.html" ? 0 : 1;
          assert.equal(await page.locator('nav [aria-current="page"]').count(), current, `${name}: the current page`);
          const unnamed = await page.locator("svg.icon:not([aria-hidden=true])").count();
          assert.equal(unnamed, 0, `${name}: an icon a screen reader would read`);
          assert.deepEqual(errors, [], name);
        }
        await context.close();
      });
    }
  }
});

test("a missing address, however deep, gets the 404 page with its style and working links", async () => {
  const context = await browser.newContext();
  const page = await context.newPage();
  const response = await page.goto(`${origin}/tierline/no/such/page`, { waitUntil: "networkidle" });
  assert.equal(response.status(), 404);
  assert.ok(await page.evaluate(() => document.styleSheets.length === 4 && document.querySelector("header img").complete));
  assert.ok(await page.evaluate(() => document.querySelector("header img").naturalWidth > 0), "the logo did not load");
  const links = await page.locator("a[href^='/']").evaluateAll((found) => found.map((one) => one.href));
  assert.ok(links.length > 0, "no link back");
  for (const link of links) {
    assert.equal((await page.request.get(link)).status(), 200, link);
  }
  await context.close();
});

test("llms.txt and sitemap.xml name every page of the menu", async () => {
  const listed = pages.filter((name) => name !== "404.html");
  const addresses = listed.map((name) => `https://docs.evocaslab.com/tierline/${name === "index.html" ? "" : name}`);
  const sitemap = await readFile(join(SITE, "sitemap.xml"), "utf8");
  const found = [...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map((one) => one[1]);
  assert.deepEqual(found.toSorted(), addresses.toSorted());
  const llms = await readFile(join(SITE, "llms.txt"), "utf8");
  for (const address of addresses) {
    assert.ok(llms.includes(`](${address})`), `llms.txt lacks ${address}`);
  }
});

test("the canary fails: axe does see faults", async () => {
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.goto(`${origin}/index.html`);
  await page.evaluate(() => {
    const image = document.createElement("img");
    image.setAttribute("src", "logo.svg");
    document.querySelector("main").append(image);
  });
  const found = await violations(page);
  assert.ok(
    found.some((line) => line.startsWith("image-alt:")),
    `the canary was not reported: ${found}`,
  );
  await context.close();
});

test("the logo moves only for a reader who has not asked for less motion, and stops", async () => {
  const logo = await readFile(join(SITE, "logo.svg"), "utf8");
  const gated = logo.match(/@media \(prefers-reduced-motion: no-preference\)\s*\{[\s\S]*?\n {4}\}/);
  if (/animation:/.test(logo)) {
    assert.ok(gated?.[0].includes("animation:"), "the animation is not behind the reduced-motion query");
    assert.equal(logo.split("animation:").length, gated[0].split("animation:").length, "an animation outside it");
    assert.ok(!/infinite/.test(logo), "the logo loops");
  }
});

test("search finds a section, keeps the query in the address and every result resolves", async () => {
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.goto(`${origin}/index.html`, { waitUntil: "networkidle" });
  await page.getByRole("button", { name: "Search" }).click();
  await page.getByRole("searchbox").fill("install");
  await page.getByRole("status").filter({ hasText: "Results:" }).waitFor();
  assert.equal(new URL(page.url()).searchParams.get("q"), "install");
  assert.deepEqual(await violations(page), []);
  const { default: index } = await import(`${SITE}search-index.js`);
  assert.ok(index.length > 0, "an empty index");
  for (const [, url] of index) {
    const [file, anchor] = url.split("#");
    const html = await readFile(join(SITE, file), "utf8");
    assert.ok(!anchor || html.includes(`id="${anchor}"`), `no anchor for ${url}`);
  }
  await page.locator("#search-results a").first().click();
  await context.close();
});

test("every page has a preview title and a link on each heading; share copies the page's address", async () => {
  const context = await browser.newContext();
  await context.grantPermissions(["clipboard-read", "clipboard-write"], { origin });
  const page = await context.newPage();
  for (const name of pages) {
    await page.goto(`${origin}/${name}`, { waitUntil: "networkidle" });
    for (const property of ["og:title", "og:description"]) {
      assert.ok(await page.locator(`meta[property="${property}"]`).getAttribute("content"), `${name}: ${property}`);
    }
    const bare = await page.locator("main :is(h2, h3):not(:has(a.anchor))").count();
    assert.equal(bare, 0, `${name}: a heading without its link`);
  }
  await page.goto(`${origin}/index.html`, { waitUntil: "networkidle" });
  // Headless Chromium has no share sheet, so the button takes the copy path.
  await page.evaluate(() => Object.defineProperty(navigator, "share", { value: undefined }));
  await page.getByRole("button", { name: "Share" }).click();
  await page.getByRole("status").filter({ hasText: "Link copied" }).waitFor();
  assert.equal(await page.evaluate(() => navigator.clipboard.readText()), "https://docs.evocaslab.com/tierline/");
  await context.close();
});
