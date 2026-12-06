// Browser test (U3): the Knowledge view over a synthetic bundle with documents and memories.
// Needs Playwright (not a repo dependency). Run by hand:  node scripts/test_workbench_knowledge.js
const { chromium } = require("playwright");
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");

const doc = (id, title, tomb) => ({ source_id: id, title, created_at: "2026-01-01T00:00:00Z", updated_at: "2026-02-01T00:00:00Z", chunks: 3, tombstoned: tomb, revisions: [{ sha256: "a".repeat(64), updated_at: null }, { sha256: "b".repeat(64), updated_at: null }] });
const bundle = {
  schema: "portfolio-workbench-v2",
  scope: { readable_sources: 1, knowledge: "k", effective: "e", stale_before: "s" },
  projects: [], details: [], capabilities: [], duplicates: [], consolidation: [], priorities: [],
  partial: false, truncated: false,
  sources: [
    { id: "registry", label: "Registry", kind: "registry", observed_at: "2026-12-06T08:29:00Z", state: "complete", gaps: [] },
    { id: "docs", label: "Chats", kind: "knowledge", observed_at: "2026-12-06T09:00:00Z", state: "complete", gaps: [] },
    { id: "mem", label: "Memories", kind: "memory", observed_at: "2026-12-06T09:01:00Z", state: "partial", gaps: ["2 memories did not fit the search budget"] },
  ],
  activity: { source: null, items: [], truncated: false },
  evidence: null,
  whatif: null,
  resume: { source: null, projects: [], without_links: 0 },
  proposals: { history: null, recommendations: null, owner_decisions: null },
  knowledge: {
    candidates: null,
    documents: { source: "docs", scopes: [{ scope: "notes", coverage: "not recorded", documents: [doc("c1", "Plan <img src=x onerror=alert(1)>", false), doc("c2", null, true)] }] },
    memories: { source: "mem", listing: { contract: "portfolio-memory-read-v1", observed_at: "2026-12-06T09:01:00Z", scope: "journal", trimmed_ids: ["x", "y"], next_offset: null, memories: [
      { id: "m1", kind: "decision", content: "Use SQLite", redacted: false, state: "active", writer: "model", confidence: 0.6, valid_from: null, valid_until: null, updated_at: "2026-11-01T00:00:00Z", subject: null, predicate: null, object: null, superseded_by: null, source_ref: null },
      { id: "m2", kind: "note", content: null, redacted: true, state: "unknown", writer: "unknown", confidence: null, valid_from: null, valid_until: null, updated_at: null, subject: null, predicate: null, object: null, superseded_by: "m9", source_ref: null },
    ] } },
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
  await page.locator("#tabs button", { hasText: "Knowledge" }).click();
  assert((await page.locator("#list").isHidden()), "knowledge has no item list");
  const k = await text("#detail");
  assert(k.includes("clear text") && k.includes("cannot recall"), "audience statement");
  assert(k.includes("Scope notes") && k.includes("Import coverage: not recorded"), "scope and coverage");
  assert(k.includes("tombstoned") && k.includes("Earlier revisions are kept"), "tombstone explained");
  assert(k.includes("2 revision(s) kept") && k.includes("aaaaaaaaaaaa"), "revisions and digests");
  assert(k.includes("Plan <img src=x onerror=alert(1)>"), "hostile title is literal text");
  assert((await page.locator("#detail img").count()) === 0, "no element created from document text");
  assert(k.includes("Memories in journal") && k.includes("Use SQLite") && k.includes("written by model"), "memory with writer");
  assert(k.includes("Sensitive memory, content withheld.") && k.includes("Superseded by m9"), "redacted and superseded memory");
  assert(k.includes("Missing: 2 memories did not fit"), "gap shown");
  assert(k.includes("not available yet") && k.includes("not the same as there being none"), "candidates honestly unavailable");
  assert((await page.locator("#detail button").count()) === 0, "no action buttons");
  await page.keyboard.press("ArrowDown"); await page.keyboard.press("/");
  assert((await text("#detail")).includes("Scope notes"));
  assert.deepStrictEqual(errors, [], "no page errors");
  assert(requests.every((u) => u.startsWith("file:")), "no network requests: " + requests);
  await browser.close();
  console.log("workbench knowledge test passed");
})().catch((e) => { console.error(e); process.exit(1); });
