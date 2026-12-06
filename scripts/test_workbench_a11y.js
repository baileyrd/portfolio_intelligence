// Browser test for keyboard, layout and live-region behaviour of the generated workbench page (U8).
//   WORKBENCH_OUT=/tmp/wb.html cargo test -p portfolio-cli --test workbench
//   node scripts/test_workbench_a11y.js /tmp/wb.html
const { chromium } = require("playwright");
const assert = require("assert");
(async () => {
  const file = process.argv[2];
  const browser = await chromium.launch();
  const ctx = await browser.newContext({ reducedMotion: "reduce", viewport: { width: 1100, height: 700 } });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto("file://" + file);
  const selected = () => page.locator("#tabs [aria-selected=true]").innerText();
  // Only the selected tab is a tab stop, so keyboard users are not made to cross every tab each time.
  assert.strictEqual(await page.locator("#tabs button[tabindex='0']").count(), 1, "one tab stop in the tab bar");
  // Arrow keys move between tabs and keep focus on the tab bar.
  await page.locator("#tabs button[tabindex='0']").focus();
  await page.keyboard.press("ArrowRight");
  assert.strictEqual(await selected(), "Projects");
  assert(await page.evaluate(() => document.activeElement.getAttribute("role") === "tab" && document.activeElement.textContent === "Projects"), "focus stays on the selected tab");
  await page.keyboard.press("End");
  assert.strictEqual(await selected(), "Sources");
  await page.keyboard.press("Home");
  assert.strictEqual(await selected(), "Overview");
  await page.keyboard.press("ArrowLeft");
  assert.strictEqual(await selected(), "Sources", "ArrowLeft wraps");
  // Enter on a tab does not pull focus away from it.
  await page.keyboard.press("Enter");
  assert(await page.evaluate(() => document.activeElement.getAttribute("role") === "tab"), "Enter leaves focus on the tab");
  // A view with a list exposes the chosen item to assistive technology.
  await page.locator("#tabs button", { hasText: "Projects" }).click();
  const active = await page.locator("#items").getAttribute("aria-activedescendant");
  assert(active && (await page.locator("#" + active).getAttribute("aria-selected")) === "true", "listbox names its selected option");
  // The panel is named and a status line announces the view, instead of re-reading the whole panel.
  assert.strictEqual(await page.locator("#detail").getAttribute("aria-label"), "Projects");
  assert.strictEqual(await page.locator("#detail").getAttribute("aria-live"), null, "the whole panel is not a live region");
  assert((await page.locator("#status").textContent()).startsWith("Projects view."), "status announces the view");
  // Filtering updates the short status line, including down to no match, without re-reading the panel.
  const total = await page.locator("#items li[role=option]").count();
  assert(total >= 2, "projects listed");
  assert.strictEqual(await page.locator("#status").textContent(), `Projects view. ${total} items.`);
  await page.locator("#filter").focus();
  await page.keyboard.type("zzzz-no-such-project");
  assert.strictEqual(await page.locator("#status").textContent(), "Projects view. No items match.", "zero results announced");
  await page.locator("#filter").fill("");
  await page.locator("#filter").press("Backspace");
  assert.strictEqual(await page.locator("#status").textContent(), `Projects view. ${total} items.`, "count restored when the filter clears");
  // A view with no list is reachable by Tab, so its scrolling content can be read from the keyboard.
  await page.setViewportSize({ width: 1100, height: 260 });
  await page.locator("#tabs button", { hasText: "Sources" }).click();
  assert.strictEqual(await page.locator("#detail").getAttribute("tabindex"), "0", "plain panel is a tab stop");
  await page.locator("#tabs button[tabindex='0']").focus();
  await page.keyboard.press("Tab");
  assert(await page.evaluate(() => document.activeElement.id === "detail"), "Tab from the tab bar lands on the panel");
  const sc = await page.evaluate(() => { const d = document.getElementById("detail"); return { over: d.scrollHeight > d.clientHeight, top: d.scrollTop }; });
  assert(sc.over, "the short viewport makes the panel scroll");
  await page.keyboard.press("PageDown");
  await page.waitForFunction((top) => document.getElementById("detail").scrollTop > top, sc.top, { timeout: 3000 }).catch(() => {});
  assert((await page.evaluate(() => document.getElementById("detail").scrollTop)) > sc.top, "keys scroll the focused panel");
  await page.setViewportSize({ width: 1100, height: 700 });
  await page.locator("#tabs button", { hasText: "Projects" }).click();
  assert.strictEqual(await page.locator("#detail").getAttribute("tabindex"), "-1", "a list view keeps the panel out of the tab order");
  // The filter box has a visible boundary (3:1 against white).
  assert.strictEqual(await page.locator("#filter").evaluate((e) => getComputedStyle(e).borderTopColor), "rgb(108, 124, 118)");
  // No motion to reduce, and nothing animates.
  assert.strictEqual(await page.evaluate(() => document.getAnimations().length), 0, "no running animations");
  // No horizontal scrolling and every tab reachable at narrow widths.
  for (const w of [1100, 800, 480, 320]) {
    await page.setViewportSize({ width: w, height: 700 });
    const r = await page.evaluate(() => ({ doc: document.documentElement.scrollWidth, win: innerWidth, nav: document.querySelector("nav").scrollWidth - document.querySelector("nav").clientWidth, detail: document.getElementById("detail").getBoundingClientRect().height }));
    assert(r.doc <= r.win, `no page-wide horizontal scroll at ${w}px: ${JSON.stringify(r)}`);
    assert(r.nav <= 0, `all tabs fit (wrapped) at ${w}px`);
    assert(r.detail > 100, `detail keeps room at ${w}px: ${r.detail}`);
  }
  assert.deepStrictEqual(errors, [], "no page errors");
  await browser.close();
  console.log("workbench accessibility test passed");
})().catch((e) => { console.error(e); process.exit(1); });
