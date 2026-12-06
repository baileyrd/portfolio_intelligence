// Browser test (U4): the Proposals view over a synthetic bundle with a handoff history.
// Needs Playwright (not a repo dependency). Run by hand:  node scripts/test_workbench_proposals.js
const { chromium } = require("playwright");
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");

const prop = { contract: "portfolio-handoff-v1", schema_version: 1, id: "f".repeat(64), owner_system: "mill-board", a: "cap-a <img src=x onerror=alert(1)>", b: "cap-b", proposed_action: "merge_candidate", rationale: "Both route requests.", potential_loss: ["a's retry policy"], remaining_validation: ["Compare error handling"], evidence: [{ repository_id: "repo-a", commit: "abcdef0123456789", path: "README.md", line: 4, sha256: "0".repeat(64) }], analyzers: ["x"], authorization: "Not authorized: this document approves nothing." };
const bundle = {
  schema: "portfolio-workbench-v2",
  scope: { readable_sources: 1, knowledge: "k", effective: "e", stale_before: "s" },
  projects: [], details: [], capabilities: [], duplicates: [], consolidation: [], priorities: [],
  partial: false, truncated: false,
  sources: [
    { id: "registry", label: "Registry", kind: "registry", observed_at: "2026-12-06T08:29:00Z", state: "complete", gaps: [] },
    { id: "hand", label: "Handoff", kind: "handoff", observed_at: null, state: "partial", gaps: ["only the newest 100 records are shown"] },
  ],
  activity: { source: null, items: [], truncated: false },
  knowledge: { documents: null, memories: null, candidates: null },
  evidence: null,
  whatif: null,
  resume: { source: null, projects: [], without_links: 0 },
  proposals: { recommendations: null, owner_decisions: null, history: { source: "hand", records: [
    { kind: "proposal", record: prop },
    { kind: "refusal", record: { a: "x", b: "y", reason: "already_decided", dossier_sha256: "9".repeat(64) } },
  ] } },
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
  await page.locator("#tabs button", { hasText: "Proposals" }).click();
  assert((await page.locator("#list").isHidden()), "proposals has no item list");
  const k = await text("#detail");
  assert(k.includes("Advisory only") && k.includes("no approved state"), "advisory statement");
  assert(k.includes("Proposed: merge candidate. Both route requests."), "proposal action and rationale");
  assert(k.includes("What could be lost: a's retry policy") && k.includes("Still to check: Compare error handling"), "loss and validation");
  assert(k.includes("repo-a README.md:4 @ abcdef0123"), "evidence cite");
  assert(k.includes("Not authorized: this document approves nothing."), "authorization line");
  assert(k.includes("The owner already decided this pair"), "refusal reason in plain words");
  assert(k.includes("Missing: only the newest 100 records are shown"), "history cap shown");
  assert(k.includes("Recommendations are not stored anywhere") && k.includes("stored records carry no approved state"), "unavailable, not empty");
  assert(k.includes("cap-a <img src=x onerror=alert(1)>"), "hostile text is literal");
  assert((await page.locator("#detail img").count()) === 0, "no element created from record text");
  assert((await page.locator("#detail button").count()) === 0, "no action buttons");
  await page.keyboard.press("ArrowDown"); await page.keyboard.press("/");
  assert((await text("#detail")).includes("Advisory only"));
  assert.deepStrictEqual(errors, [], "no page errors");
  assert(requests.every((u) => u.startsWith("file:")), "no network requests: " + requests);
  await browser.close();
  console.log("workbench proposals test passed");
})().catch((e) => { console.error(e); process.exit(1); });
