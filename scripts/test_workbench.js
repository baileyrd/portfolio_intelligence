// Browser test for the generated workbench page (#1048). Needs Playwright (not a repo dependency).
//   WORKBENCH_OUT=/tmp/wb.html cargo test -p portfolio-cli --test workbench
//   node scripts/test_workbench.js /tmp/wb.html
const { chromium } = require("playwright");
const assert = require("assert");
(async () => {
  const file = process.argv[2];
  const browser = await chromium.launch();
  const page = await browser.newPage();
  const errors = [], requests = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("request", (r) => requests.push(r.url()));
  await page.goto("file://" + file);
  const text = (sel) => page.locator(sel).innerText();
  // Initial state is the Overview: no item list, sources shown, scope shown.
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Overview");
  assert((await page.locator("#list").isHidden()), "overview has no item list");
  assert((await text("#detail")).includes("Registry"), "freshness lists the registry");
  assert((await text("#detail")).includes("Not ranked"), "overview says it does not rank");
  await page.keyboard.press("ArrowDown"); // no list here: must not break anything
  await page.keyboard.press("/"); // no list to filter: must not steal focus into a hidden input
  assert(!(await page.locator("#filter").evaluate((e) => e === document.activeElement)), "filter not focused on overview");
  await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Projects");
  // Projects: items listed, scope shown, first project detail loaded.
  assert((await page.locator("#items li[role=option]").count()) >= 2, "projects listed");
  assert((await text("#scope")).includes("readable sources"), "scope shown");
  assert((await page.locator("#items li[aria-selected=true]").count()) === 1);
  const first = await text("#detail h2");
  // Keyboard: ArrowDown moves selection and changes detail; ArrowUp returns.
  await page.keyboard.press("ArrowDown");
  assert((await text("#detail h2")) !== first, "arrow down changes detail");
  await page.keyboard.press("ArrowUp");
  assert((await text("#detail h2")) === first, "arrow up returns");
  // Tab switching with ] and [, and scope persists across views.
  await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Capabilities");
  assert((await text("#scope")).includes("readable sources"), "scope persists across views");
  await page.keyboard.press("]"); await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Priorities");
  assert((await text("#detail")).includes("No objectives are claimed"), "empty priorities state is explicit");
  await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "What-if");
  assert((await text("#detail")).includes("not the same as there being nothing to rank"), "what-if without a source says so");
  await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Activity");
  assert((await page.locator("#list").isHidden()), "activity has no item list");
  assert((await text("#detail")).includes("No activity source was named"), "activity without a source says so");
  await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Knowledge");
  assert((await text("#detail")).includes("nothing to show here"), "knowledge without a source says so");
  await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Proposals");
  assert((await text("#detail")).includes("No handoff history was named"), "proposals without a source says so");
  assert((await text("#detail")).includes("not the same as there being none"), "recommendations unavailable, not empty");
  await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Resume");
  assert((await text("#detail")).includes("No activity source was named"), "resume without a source says so");
  await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Evidence");
  assert((await text("#detail")).includes("not the same as there being no evidence"), "evidence without a source says so");
  await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Sources");
  assert((await page.locator("#list").isHidden()), "sources has no item list");
  assert((await text("#detail")).includes("Copies of this file cannot be recalled"), "sources states the copy limit");
  for (let i = 0; i < 10; i++) await page.keyboard.press("[");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Projects");
  // Filter: "/" focuses, no match shows the empty state, Escape returns to the list.
  await page.keyboard.press("/");
  await page.keyboard.type("zzzz-no-such-thing");
  assert((await text("#items")).includes("No match"), "filter empty state");
  await page.fill("#filter", "");
  await page.keyboard.press("Escape");
  // Relationship navigation and Backspace back.
  const link = page.locator("#detail a").first();
  if ((await link.count()) > 0) {
    const before = await text("#detail h2");
    await link.click();
    await page.keyboard.press("Backspace");
    assert((await text("#detail h2")) === before, "backspace returns after following a relationship");
  }
  assert.deepStrictEqual(errors, [], "no page errors");
  assert(requests.every((u) => u.startsWith("file:")), "no network requests: " + requests);
  await browser.close();
  console.log("workbench browser test passed");
})().catch((e) => { console.error(e); process.exit(1); });
