// Browser test (U2): the Overview and Activity views over a synthetic bundle with an activity source.
// Needs Playwright (not a repo dependency). Run by hand:  node scripts/test_workbench_activity.js
const { chromium } = require("playwright");
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");

const repo = (n) => ({ id: `repo-gh-${n}`, kind: "repository", label: `repo-${n}` });
const item = (kind, basis, detail) => ({ kind, basis, advisory: true, decision_required: true, snapshot_generated_at: "t", snapshot_complete: true, detail });
const bundle = {
  schema: "portfolio-workbench-v2",
  scope: { readable_sources: 1, knowledge: "k", effective: "e", stale_before: "s" },
  projects: [repo(1), repo(2), { id: "proj-a", kind: "project", label: "Alpha" }],
  details: [], capabilities: [], duplicates: [], consolidation: [], priorities: [],
  partial: false, truncated: false,
  sources: [
    { id: "registry", label: "Registry", kind: "registry", observed_at: "2026-12-06T08:29:00Z", state: "complete", gaps: [] },
    { id: "activity", label: "GitHub activity </script><b>x</b>", kind: "derived", observed_at: "2026-12-05T21:10:00Z", state: "partial", gaps: ["3 repositories were not observed"] },
  ],
  evidence: null,
  whatif: null,
  resume: { source: null, projects: [], without_links: 0 },
  proposals: { history: null, recommendations: null, owner_decisions: null },
  knowledge: { documents: null, memories: null, candidates: null },
  activity: {
    source: "activity", truncated: false, items: [
      item("dormancy_candidate", "observed", { repository: "repo-gh-1", last_work_at: "2026-06-02T00:00:00Z", idle_days: 187, window_days: 180, flags: [], note: "Observed inactivity for the window, not abandonment; the owner decides lifecycle." }),
      item("link_candidate", "inferred", { repository: "repo-gh-1", project: "proj-a", label: "unverified_name_match", flags: ["fork"], verified: false, note: "A name match only; nothing is linked or written to the registry." }),
      item("activity_observation", "observed", { repository: "repo-gh-2", activity_kind: "meaningful_work", occurred_at: "2026-12-01T00:00:00Z", description: "merged <img src=x onerror=alert(1)>", complete: false, flags: [] }),
    ],
  },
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
  // Overview: needs-a-person lines in fixed kind order (inferred before observed), source freshness shown.
  const overview = await text("#detail");
  assert(overview.includes("Not ranked"), "overview says it does not rank");
  assert(overview.indexOf("link candidate") < overview.indexOf("no work inside the window"), "inferred before observed");
  assert(overview.includes("1 source(s) are incomplete"), "incomplete source is flagged");
  assert(overview.includes("Missing: 3 repositories were not observed"), "gap shown in freshness");
  // The Activity link navigates; the Activity view shows the three sections and the advisory note.
  await page.locator("#detail a", { hasText: "Activity" }).first().click();
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Activity");
  const act = await text("#detail");
  assert(act.includes("Dormancy candidates") && act.includes("Link candidates") && act.includes("Activity observations"));
  assert(act.includes("repo-1 last had work on 2026-06-02T00:00:00Z, 187 days ago"), "dormancy row");
  assert(act.includes("repo-1 may belong to Alpha"), "link row names the project");
  assert(act.includes("Needs your decision. Nothing has been changed."), "advisory note");
  assert(act.includes("Counts may be low"), "gap note");
  assert((await page.locator("#detail .badge.inferred").count()) >= 1 && (await page.locator("#detail .badge.observed").count()) >= 1, "provenance badges");
  assert((await page.locator("#detail button").count()) === 0, "advisory items carry no action button");
  // Hostile text is shown as text, never parsed.
  assert((await page.locator("#detail img").count()) === 0, "no element created from evidence text");
  assert(act.includes("<img src=x onerror=alert(1)>"), "hostile text is literal");
  // Arrow and filter keys do nothing on a list-less view.
  await page.keyboard.press("ArrowDown"); await page.keyboard.press("/");
  assert((await text("#detail")).includes("Dormancy candidates"));
  assert.deepStrictEqual(errors, [], "no page errors");
  assert(requests.every((u) => u.startsWith("file:")), "no network requests: " + requests);
  await browser.close();
  console.log("workbench activity test passed");
})().catch((e) => { console.error(e); process.exit(1); });
