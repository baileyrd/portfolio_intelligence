// Browser test (U7): the What-if view over a synthetic bundle.
// Needs Playwright (not a repo dependency). Run by hand:  node scripts/test_workbench_whatif.js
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
  evidence: null,
  whatif: { source: "pri", contract: "portfolio-priorities-report-v1", schema_version: 1,
    report: { schema_version: 1, ranking: [
      { position: 1, tied_with_previous: false, score: { subject: "alpha <img src=x onerror=alert(1)>", score_milli: 61500, coverage_pct: 80, low_confidence: true, unknown: ["remaining_effort"], contributions: [] } },
      { position: 2, tied_with_previous: true, score: { subject: "beta", score_milli: null, coverage_pct: 0, low_confidence: true, unknown: [], contributions: [] } },
    ],
      next_action: null, reason: "No scored subject is free of known blockers (cycle, unresolved prerequisite or unknown effort).",
      alternatives: [{ subject: "alpha", position: 1, feasibility: { state: "blocked", unresolved: ["lib"] } }],
      factor_coverage: [{ factor: "strategic_value", weight: 10, coverage: { measured: 1, owner_estimate: 1, inferred: 0, unknown: 1 } }], knobs: { weights: [], effort_ceiling_days: 60, dependency_ceiling: 10 } },
    comparisons: [
      { scenario: "s1", comparison: { scenario: "s1", baseline: [], projected: [], rank_changes: [{ subject: "beta", before: 2, after: 1 }], feasibility: { state: "no_known_blocker" }, downstream: [{ subject: "app", effect: "loses_prerequisite" }], assumptions: ["archiving removes it from the ranking"] } },
      { scenario: "s2", error: "override for unknown subject x" },
    ] },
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
  await page.locator("#tabs button", { hasText: "What-if" }).click();
  assert(await page.locator("#list").isHidden(), "what-if has no item list");
  const k = await text("#detail");
  assert(k.includes("Advisory only") && k.includes("nothing is reprioritized"), "advisory statement");
  assert(k.includes("alpha <img src=x onerror=alert(1)>") && (await page.locator("#detail img").count()) === 0, "hostile subject is literal");
  assert(k.includes("Score 61.500 over 80%") && k.includes("low confidence"), "score and confidence");
  assert(k.includes("no score") && k.includes("tied with the one above"), "unscored and tie shown");
  assert(k.includes("Unknown, left out of the score: remaining_effort"), "unknown factors named");
  assert(k.includes("No scored subject is free of known blockers"), "no next step says why");
  assert(k.includes("Blocked by: lib."), "blocked alternative");
  assert(k.includes("1 measured, 1 owner estimate, 0 inferred, 1 unknown"), "coverage shown");
  assert(k.includes("beta: #2 to #1") && k.includes("score impact unknown: app"), "scenario effects");
  assert(k.includes("Nothing known blocks it. That is an assumption, not a plan."), "feasibility is not a plan");
  assert(k.includes("This scenario could not be compared: override for unknown subject x"), "scenario error shown");
  assert((await page.locator("#detail button").count()) === 0, "no action buttons");
  assert(!k.includes("stale evidence"), "fresh evidence shows no stale note");
  // Same ranking and score with a stale contribution: the page must say so, in the ranking and the next step.
  const withStale = (stale) => {
    const b = JSON.parse(JSON.stringify(bundle));
    const sc = { subject: "gamma", score_milli: 50000, coverage_pct: 100, low_confidence: false, unknown: [],
      contributions: [{ factor: "maturity", label: "measured", raw: 40, normalized: 40, weight: 1, weighted: 40, stale }] };
    const ranked = { position: 1, tied_with_previous: false, score: sc };
    b.whatif.report.ranking = [ranked];
    b.whatif.report.next_action = { subject: "gamma", action: "resume", why_now: ["Ranked #1."], evidence_ids: [], estimated_factors: [], score: ranked };
    b.whatif.report.alternatives = [];
    return b;
  };
  const view = async (b) => {
    const f = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "wb-")), "page.html");
    fs.writeFileSync(f, template.replace("null /*BUNDLE*/", JSON.stringify(b).replace(/</g, "\\u003c")));
    await page.goto("file://" + f);
    await page.locator("#tabs button", { hasText: "What-if" }).click();
    return text("#detail");
  };
  const fresh = await view(withStale(false)), old = await view(withStale(true));
  assert(!fresh.includes("stale evidence"), "fresh recommendation carries no stale note");
  assert((old.match(/Rests on stale evidence: maturity/g) || []).length === 2, "stale note on the next step and the ranking row");
  assert(old.includes("The score is not reduced for it.") && old.includes("Score 50.000"), "no invented penalty");
  assert.deepStrictEqual(errors, [], "no page errors");
  assert(requests.every((u) => u.startsWith("file:")), "no network requests: " + requests);
  await browser.close();
  console.log("workbench what-if test passed");
})().catch((e) => { console.error(e); process.exit(1); });
