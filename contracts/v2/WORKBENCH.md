# Local workbench (#1048)

`portfolio-cli workbench DATABASE REGISTRY_ID POLICY_JSON OUTPUT_HTML [KNOWLEDGE EFFECTIVE STALE_BEFORE]`
writes one self-contained HTML file (`web/workbench/index.html` with data embedded). Exit 0 complete,
2 when the registry declares a whole-registry gap (the page then shows a Partial banner).

The page is a view over one snapshot of the query layer, not a registry: `portfolio_app::workbench`
runs the `agent_query` queries (and the `registry_query` entity list) under the current grant, follows
cursors up to a bound and embeds the answers as `portfolio-workbench-v1` JSON. Nothing is ranked or
decided in the page. Hidden sources leave no trace; the header shows the grant size, knowledge and
effective times on every view, so the access scope persists across views. Regenerate after any grant
or registry change.

Views: Projects (context, relationships, similar, advisory next steps; relationship links navigate),
Capabilities, Duplicates (candidates, with consolidation tradeoffs and the owner-decision note),
Priorities (claimed objectives only). States: loading, empty (no data, no match, no objectives),
unavailable (no detail in scope), partial/truncated banners, conflicting (unresolved conflicts).
Keys: `/` filter, arrows choose, Enter focuses detail, `[` `]` switch views, Backspace back.

Stack: plain HTML, CSS and JS; no dependency, no build step, no network (CSP `default-src 'none'`),
text set via `textContent` only. Existing ecosystem reuse was compared: a UI framework or a second
vendored library would add a dependency (D14) for no behaviour the page needs. The city view
(D62/D69) stays separate.

Tests: `crates/portfolio-cli/tests/workbench.rs` (self-contained page, bundle content, revocation,
partial exit, hostile `</script>`); `scripts/test_workbench.js` drives the real page in Chromium for
keyboard navigation, view switching, filter and empty states, relationship navigation and no network
(needs Playwright, which is not a repo dependency; see the script header). `scripts/test_workbench_qualifiers.js` does the same on a synthetic bundle to show that Priorities keeps an uncertain or stale claim's qualifiers and leaves a certain, fresh one plain. Both browser scripts are run by hand, not in CI.
