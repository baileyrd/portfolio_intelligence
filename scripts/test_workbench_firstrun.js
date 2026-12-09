// Browser test (U8): the first-run explanation on a thin snapshot. Run by hand:  node scripts/test_workbench_firstrun.js
const { chromium } = require("playwright");
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");

const make = (over) => Object.assign({
  schema: "portfolio-workbench-v2",
  scope: { readable_sources: 135, knowledge: "k", effective: "e", stale_before: "s" },
  projects: [{ id: "p1", label: "One", kind: "repository" }], details: [], capabilities: [], duplicates: [], consolidation: [], priorities: [],
  partial: true, truncated: false,
  sources: [{ id: "registry", label: "Registry", kind: "registry", observed_at: null, cutoff: "k", state: "partial", gaps: ["the registry declares a whole-registry gap"] }],
  activity: { source: null, items: [], truncated: false }, knowledge: { documents: null, memories: null, candidates: null },
  proposals: { history: null, recommendations: null, owner_decisions: null }, whatif: null, evidence: null,
}, over);

async function overview(browser, bundle) {
  const template = fs.readFileSync(path.join(__dirname, "..", "web", "workbench", "index.html"), "utf8");
  const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "wb-")), "page.html");
  fs.writeFileSync(file, template.replace("null /*BUNDLE*/", JSON.stringify(bundle).replace(/</g, "\\u003c")));
  const page = await browser.newPage(); const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto("file://" + file);
  const text = await page.locator("#detail").innerText(); await page.close();
  assert.deepStrictEqual(errors, []);
  return text;
}

(async () => {
  const browser = await chromium.launch();
  const thin = await overview(browser, make({}));
  assert(thin.includes("Why this snapshot looks empty") && thin.includes("sync, extract, policy and publish"), "thin snapshot explains");
  assert(thin.includes("No derived source was named") && thin.includes("SOURCES_JSON") && thin.includes("usually an incomplete sync"), "sources and gap explained");
  const rich = await overview(browser, make({ partial: false, projects: [{ id: "a", label: "A", kind: "project" }, { id: "b", label: "B", kind: "project" }],
    sources: [{ id: "registry", label: "Registry", kind: "registry", observed_at: null, cutoff: "k", state: "complete", gaps: [] }, { id: "act", label: "Activity", kind: "activity", observed_at: "2026-12-01T00:00:00Z", cutoff: null, state: "complete", gaps: [] }] }));
  assert(!rich.includes("Why this snapshot looks empty"), "no explanation on a populated snapshot");
  await browser.close(); console.log("ok");
})().catch((e) => { console.error(e); process.exit(1); });
