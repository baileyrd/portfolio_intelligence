// Browser test (U5): the Resume view over a synthetic bundle.
// Needs Playwright (not a repo dependency). Run by hand:  node scripts/test_workbench_resume.js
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
  sources: [{ id: "registry", label: "Registry", kind: "registry", observed_at: null, cutoff: "k", state: "complete", gaps: [] }],
  activity: { source: null, items: [], truncated: false },
  knowledge: { documents: null, memories: null, candidates: null },
  proposals: { history: null, recommendations: null, owner_decisions: null },
  evidence: null,
  whatif: null,
  resume: { source: "act", without_links: 2, projects: [{
    analyzer: "t", project_id: "p1", name: "Alpha <img src=x onerror=alert(1)>", as_of: "2026-12-06T00:00:00Z", dormancy: "dormant_with_open_intent", last_push: null,
    sources: { registry: "available", activity: "available", knowledge: "unavailable", memory: "unavailable", board: "unavailable" },
    fields: {
      purpose: field("no_evidence"),
      last_meaningful_activity: field("known", { items: [{ text: "merged the cache PR", basis: "inferred", sources: [{ family: "activity", locator: "repo-gh-1" }], stale: true }] }),
      dependencies: field("known", { items: [{ text: "uses repo-gh-9", basis: "inferred", sources: [{ family: "activity", locator: "l1" }], stale: false, standing: "uncertain" }] }),
      next_action: field("conflicting", { items: [{ text: "ship", basis: "planned", sources: [{ family: "board", locator: "12" }], stale: false }, { text: "rewrite", basis: "owner_stated", sources: [{ family: "memory", locator: "m1" }], stale: false }] }),
      blockers: field("source_unavailable", { sources: ["board", "memory"] }),
    },
  }] },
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
  await page.locator("#tabs button", { hasText: "Resume" }).click();
  assert((await page.locator("#list").isHidden()), "resume has no item list");
  const k = await text("#detail");
  assert(k.includes("Advisory only") && k.includes("name match, not a fact"), "advisory statement");
  assert(k.includes("not abandoned"), "open intent keeps it from being called abandoned");
  assert(k.includes("Alpha <img src=x onerror=alert(1)>") && (await page.locator("#detail img").count()) === 0, "hostile name is literal");
  assert(k.includes("merged the cache PR") && k.includes("older than the staleness window"), "stale item flagged");
  assert(k.includes("uncertain") && k.includes("uses repo-gh-9"), "standing shown");
  assert(k.includes("Sources disagree; none is chosen.") && k.includes("ship") && k.includes("rewrite"), "conflict lists every candidate");
  assert(k.includes("Not known. Could not be read: board, memory. Absence proves nothing."), "unavailable is not empty");
  assert(k.includes("No evidence recorded."), "no evidence says so");
  assert(k.includes("Not gathered for this view: knowledge, memory, board."), "ungathered sources named");
  assert(k.includes("2 visible project(s) have no linked repository"), "unlisted projects counted");
  assert((await page.locator("#detail button").count()) === 0, "no action buttons");
  await page.keyboard.press("ArrowDown"); await page.keyboard.press("/");
  assert((await text("#detail")).includes("not abandoned"));
  // Open intent not read: the page must not say "no open intent on record".
  const unchecked = JSON.parse(JSON.stringify(bundle));
  unchecked.resume.projects[0].dormancy = "dormant_intent_unchecked";
  const file2 = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "wb-")), "page.html");
  fs.writeFileSync(file2, template.replace("null /*BUNDLE*/", JSON.stringify(unchecked).replace(/</g, "\\u003c")));
  await page.goto("file://" + file2);
  await page.locator("#tabs button", { hasText: "Resume" }).click();
  const u = await text("#detail");
  assert(u.includes("was not checked") && !u.includes("no open intent on record"), "unchecked intent is not reported as none");
  assert.deepStrictEqual(errors, [], "no page errors");
  assert(requests.every((u) => u.startsWith("file:")), "no network requests: " + requests);
  await browser.close();
  console.log("workbench resume test passed");
})().catch((e) => { console.error(e); process.exit(1); });
