// Browser test (U6): the Evidence view over a synthetic bundle.
// Needs Playwright (not a repo dependency). Run by hand:  node scripts/test_workbench_evidence.js
const { chromium } = require("playwright");
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");

const field = (state, rest) => Object.assign({ state }, rest || {});
const bundle = {
  schema: "portfolio-workbench-v2",
  scope: { readable_sources: 1, knowledge: "k", effective: "e", stale_before: "s" },
  projects: [], details: [], capabilities: [], duplicates: [], consolidation: [], priorities: [],
  partial: false, truncated: false,
  sources: [{ id: "registry", label: "Registry", kind: "registry", observed_at: null, cutoff: "k", state: "complete", gaps: [] }, { id: "ev", label: "Evidence", kind: "evidence", observed_at: "2026-12-01T00:00:00Z", cutoff: null, state: "partial", gaps: ["1 scopes hold more refs than the 500 listed"] }],
  activity: { source: null, items: [], truncated: false },
  knowledge: { documents: null, memories: null, candidates: null },
  proposals: { history: null, recommendations: null, owner_decisions: null },
  whatif: null,
  evidence: null,
  evidence: { source: "ev", scopes: [{ scope: "open", truncated: true, refs: [
    { id: "ev-<img src=x onerror=alert(1)>", occurred_at: "2026-11-01T09:00:00Z", recorded_at: "2026-11-01T09:05:00Z", sha256: "aa", access_scope: "project-x" },
    { id: "ev-2", occurred_at: null, recorded_at: null, sha256: null, access_scope: null },
  ] }] },
};

(async () => {
  const template = fs.readFileSync(path.join(__dirname, "..", "web", "workbench", "index.html"), "utf8");
  const data = JSON.stringify(bundle).replace(/</g, "\\u003c");
  const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "wb-")), "page.html");
  fs.writeFileSync(file, template.replace("null /*BUNDLE*/", data));
  const browser = await chromium.launch();
  const page = await browser.newPage();
  const errors = [], requests = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("request", (r) => requests.push(r.url()));
  await page.goto("file://" + file);
  const text = (sel) => page.locator(sel).innerText();
  await page.locator("#tabs button", { hasText: "Evidence" }).click();
  assert(await page.locator("#list").isHidden(), "evidence has no item list");
  const k = await text("#detail");
  assert(k.includes("not proof that anything is true"), "pointer, not proof");
  assert(k.includes("ev-<img src=x onerror=alert(1)>") && (await page.locator("#detail img").count()) === 0, "hostile id is literal");
  assert(k.includes("Occurred 2026-11-01T09:00:00Z · recorded 2026-11-01T09:05:00Z"), "both times kept apart");
  assert(k.includes("Occurred unknown · recorded unknown"), "unknown stays unknown");
  assert(k.includes("Digest not supplied · access label none given"), "missing digest and label say so");
  assert(k.includes("More references exist than are listed here."), "truncation said");
  assert(k.includes("Missing: 1 scopes hold more refs"), "gap said");
  assert((await page.locator("#detail button").count()) === 0, "no action buttons");
  assert.deepStrictEqual(errors, [], "no page errors");
  assert(requests.every((u) => u.startsWith("file:")), "no network requests: " + requests);
  await browser.close();
  console.log("workbench evidence test passed");
})().catch((e) => { console.error(e); process.exit(1); });
