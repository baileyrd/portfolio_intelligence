// Browser test (#1048): the Priorities view keeps a claim's applicability and staleness.
// Builds a page from the real template with a synthetic bundle; needs Playwright (not a repo dependency).
//   node scripts/test_workbench_qualifiers.js
const { chromium } = require("playwright");
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");

const claim = (subject, applicability, stale) => ({
  claim_id: `c-${subject}`, subject, predicate: "pursues", object: "obj-1", basis: "declared",
  status: "observed", applicability, evidence_ids: [], stale,
});
const bundle = {
  schema: "portfolio-workbench-v2",
  scope: { readable_sources: 1, knowledge: "k", effective: "e", stale_before: "s" },
  projects: [], details: [], capabilities: [], duplicates: [], consolidation: [],
  priorities: [{
    objective: { id: "obj-1", label: "Objective" },
    pursued_by: [claim("repo-uncertain", "uncertain", true), claim("repo-certain", "certain", false)],
  }],
  partial: false, truncated: false,
  activity: { source: null, items: [], truncated: false },
  evidence: null,
  whatif: null,
  resume: { source: null, projects: [], without_links: 0 },
  proposals: { history: null, recommendations: null, owner_decisions: null },
  knowledge: { documents: null, memories: null, candidates: null },
  sources: [{ id: "registry", label: "Registry", kind: "registry", observed_at: "k", state: "complete", gaps: [] }],
};

(async () => {
  const template = fs.readFileSync(path.join(__dirname, "..", "web", "workbench", "index.html"), "utf8");
  const data = JSON.stringify(bundle).replace(/</g, "\\u003c");
  assert(template.split("null /*BUNDLE*/").length === 2, "template has one bundle marker");
  const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "wb-")), "page.html");
  fs.writeFileSync(file, template.replace("null /*BUNDLE*/", data));

  const browser = await chromium.launch();
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto("file://" + file);
  for (let i = 0; i < 4; i++) await page.keyboard.press("]");
  assert((await page.locator("#tabs [aria-selected=true]").innerText()) === "Priorities");
  const row = (who) => page.locator("#detail .row", { hasText: who }).innerText();
  const uncertain = await row("repo-uncertain");
  const certain = await row("repo-certain");
  assert(uncertain.includes("dates uncertain") && uncertain.includes("stale"), "uncertain, stale claim is qualified: " + uncertain);
  assert(!certain.includes("uncertain") && !certain.includes("stale"), "certain, fresh claim is not: " + certain);
  assert.deepStrictEqual(errors, [], "no page errors");
  await browser.close();
  console.log("workbench qualifier test passed");
})().catch((e) => { console.error(e); process.exit(1); });
