/* skills-view demo data: an imaginary shop's skills library. Nothing here is real. */
window.__SNAP={
"/api/meta": {
"generated_at": "2026-12-02T09:00:00Z",
"usage_rows": 6,
"budget_tokens": 2000
},
"/api/skills": {
"skills": [
{
"name": "release-review",
"kind": "skill",
"tier": "always-on",
"domain": "Shop",
"path": "release-review/SKILL.md",
"description": "End-to-end release review for the shop monorepo: the 6-section checklist, a dry-run deploy to staging, then a go/no-go summary. Use when asked to \"review this release\", \"is this ready to ship\" or \"run the release checklist\". ⚠️ Never deploy to production from this skill; it stops at the go/no-go report. Read [[migration-gotchas]] before approving any release that ships a migration.",
"desc_chars": 384,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 420,
"references": [
"checklist.md",
"rollback.md"
],
"xrefs": [
"lint-rules",
"migration-gotchas"
],
"usage": {
"total": 3,
"invocations": 3,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "incident-autopsy",
"kind": "skill",
"tier": "always-on",
"domain": "Shop",
"path": "incident-autopsy/SKILL.md",
"description": "Runs a blameless incident autopsy: pulls the alert timeline, reconstructs what happened minute by minute, and drafts the write-up. Use when asked to \"do an autopsy\", \"write up the incident\" or \"what happened last night\". Read-only: it never changes alerts or dashboards.",
"desc_chars": 270,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 180,
"references": [
"timeline-template.md"
],
"xrefs": [
"observability-map"
],
"usage": {
"total": 3,
"invocations": 3,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "changelog-writer",
"kind": "skill",
"tier": "always-on",
"domain": "Meta",
"path": "changelog-writer/SKILL.md",
"description": "Writes a user-facing changelog from merged PRs since the last tag, grouped by feature and fix. Use when asked to \"write the changelog\" or \"what shipped this week\".",
"desc_chars": 163,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 95,
"references": [],
"xrefs": [],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "skills-doctor",
"kind": "skill",
"tier": "always-on",
"domain": "Meta",
"path": "skills-doctor/SKILL.md",
"description": "Health check for the skills folder: frontmatter lint, bodies over 500 lines, descriptions that are cut off, and listing cost. Report-only — never edits skills. Use when asked to \"check the skills repo\".",
"desc_chars": 202,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 60,
"references": [],
"xrefs": [],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "pr-slop-check",
"kind": "skill",
"tier": "always-on",
"domain": "Shop",
"path": "pr-slop-check/SKILL.md",
"description": "Reuse-first review of a PR: hunts reinvented helpers, duplicate implementations and dead code, ranked by lines saved. Use when asked to \"sniff this PR\" or \"is there slop in this diff\". Complements [[release-review]], which owns the checklist.",
"desc_chars": 242,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 140,
"references": [
"patterns.md",
"report-template.md"
],
"xrefs": [
"lint-rules"
],
"usage": {
"total": 4,
"invocations": 4,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "checkout-timeout",
"kind": "runbook",
"tier": "always-on",
"domain": "Shop",
"path": "checkout-timeout/SKILL.md",
"description": "Runbook for \"checkout hangs at payment\" tickets. Root cause is usually a stuck payment consumer, not the web app. ⚠️ 30-second timeouts come from the gateway, not the app, so app logs are a red herring. See [[queue-topology]] for the consumer layout and [[infra-map]] for host access.",
"desc_chars": 284,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 210,
"references": [],
"xrefs": [
"infra-map",
"queue-topology"
],
"usage": {
"total": 1,
"invocations": 1,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "login-redirect-loop",
"kind": "runbook",
"tier": "always-on",
"domain": "Shop",
"path": "login-redirect-loop/SKILL.md",
"description": "Runbook for \"users bounce back to the login page\" tickets. Covers the three places the session can be dropped: the cookie scope, the CDN cache and the auth callback. Distinct from a real auth outage — check [[cache-traps]] first, a stale session cookie looks identical.",
"desc_chars": 269,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 160,
"references": [],
"xrefs": [
"cache-traps"
],
"usage": {
"total": 1,
"invocations": 1,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "webhook-retry-storm",
"kind": "runbook",
"tier": "always-on",
"domain": "Shop",
"path": "webhook-retry-storm/SKILL.md",
"description": "Runbook for duplicate order webhooks. Retry storms show up as duplicate deliveries, not as errors, so dashboards look green. Load before diagnosing any \"customers got two confirmation emails\" ticket.",
"desc_chars": 199,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 240,
"references": [],
"xrefs": [
"queue-topology"
],
"usage": {
"total": 1,
"invocations": 1,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "export-missing-rows",
"kind": "runbook",
"tier": "always-on",
"domain": "Shop",
"path": "export-missing-rows/SKILL.md",
"description": "Runbook for \"the CSV export is missing orders\" tickets. Exports read from the replica, which lags the primary by up to two minutes; rows created in that window silently drop. See [[payments-flow]] for where orders are written.",
"desc_chars": 226,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 120,
"references": [],
"xrefs": [
"payments-flow"
],
"usage": {
"total": 1,
"invocations": 1,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "search-results-stale",
"kind": "runbook",
"tier": "always-on",
"domain": "Shop",
"path": "search-results-stale/SKILL.md",
"description": "Runbook for \"new products don't show up in search\". The indexer batches every ten minutes; a failed batch is retried only once. Read [[search-indexer]] before reindexing anything.",
"desc_chars": 179,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 130,
"references": [],
"xrefs": [
"search-indexer"
],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "email-bounce-spike",
"kind": "runbook",
"tier": "always-on",
"domain": "Shop",
"path": "email-bounce-spike/SKILL.md",
"description": "Runbook for a sudden spike in bounced order emails. Usually a DNS or sender-reputation change, rarely the template. ⚠️ Do not resend in bulk without approval; it makes the reputation problem worse.",
"desc_chars": 197,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 90,
"references": [],
"xrefs": [],
"usage": {
"total": 1,
"invocations": 1,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "migration-gotchas",
"kind": "gotcha",
"tier": "always-on",
"domain": "Shop",
"path": "migration-gotchas/SKILL.md",
"description": "Database migration rules for the shop. ⚠️ Never edit a migration that has been applied anywhere; add a new one. Renaming a column needs two deploys. Large backfills must run in batches or they lock the orders table.",
"desc_chars": 215,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 310,
"references": [
"zero-downtime.md"
],
"xrefs": [],
"usage": {
"total": 2,
"invocations": 2,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "cache-traps",
"kind": "gotcha",
"tier": "always-on",
"domain": "Shop",
"path": "cache-traps/SKILL.md",
"description": "Known cache traps: the CDN caches redirects for an hour, session cookies are scoped to the apex domain, and a stale cookie looks exactly like an auth bug. Read before debugging anything that \"works in incognito\".",
"desc_chars": 212,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 140,
"references": [],
"xrefs": [],
"usage": {
"total": 1,
"invocations": 1,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "lint-rules",
"kind": "gotcha",
"tier": "always-on",
"domain": "Shop",
"path": "lint-rules/SKILL.md",
"description": "Lint conventions for the shop repo: no type assertions, no default exports, no console. ⚠️ Don't disable rules inline; fix the code or raise it. Read before writing any new TypeScript.",
"desc_chars": 184,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 90,
"references": [],
"xrefs": [],
"usage": {
"total": 2,
"invocations": 2,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "local-dev-gotchas",
"kind": "gotcha",
"tier": "always-on",
"domain": "Infra",
"path": "local-dev-gotchas/SKILL.md",
"description": "Recurring local development traps: the dev server needs a full restart after a new env var, the seed script assumes an empty database, and Docker volumes keep stale node_modules. Read when local behaves differently from CI.",
"desc_chars": 223,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 260,
"references": [],
"xrefs": [
"ci-pipeline"
],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "infra-map",
"kind": "map",
"tier": "always-on",
"domain": "Infra",
"path": "infra-map/SKILL.md",
"description": "Operational map of the shop infrastructure: hosts, roles, databases, domains, monitoring and backups, with a diagnostic playbook. ⚠️ PROD IS LIVE — treat prod as read-only without explicit permission. Read before touching any server.",
"desc_chars": 233,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 1900,
"references": [
"hosts.md",
"dns.md",
"backups.md"
],
"xrefs": [],
"usage": {
"total": 2,
"invocations": 2,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "queue-topology",
"kind": "map",
"tier": "always-on",
"domain": "Infra",
"path": "queue-topology/SKILL.md",
"description": "How the order queues are wired: producers, consumers, dead-letter queues and retry policy. ⚠️ Never purge a dead-letter queue in production. Read before restarting any consumer.",
"desc_chars": 177,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 640,
"references": [
"consumers.md"
],
"xrefs": [],
"usage": {
"total": 2,
"invocations": 2,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "payments-flow",
"kind": "map",
"tier": "always-on",
"domain": "Shop",
"path": "payments-flow/SKILL.md",
"description": "The payment flow end to end, from cart to captured charge, with where each record is written and which service owns it.",
"desc_chars": 119,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 380,
"references": [],
"xrefs": [],
"usage": {
"total": 1,
"invocations": 1,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "observability-map",
"kind": "map",
"tier": "always-on",
"domain": "Infra",
"path": "observability-map/SKILL.md",
"description": "Where every dashboard, alert and log stream lives, and which ones page whom. Read before asking \"is anything broken right now\".",
"desc_chars": 127,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 220,
"references": [],
"xrefs": [],
"usage": {
"total": 1,
"invocations": 1,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "search-indexer",
"kind": "map",
"tier": "always-on",
"domain": "Shop",
"path": "search-indexer/SKILL.md",
"description": "How products reach search: change events, the ten-minute batch indexer, and the reindex job. Includes the numbers: about 40k products, a full reindex takes 25 minutes.",
"desc_chars": 167,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 300,
"references": [],
"xrefs": [],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "ci-pipeline",
"kind": "map",
"tier": "always-on",
"domain": "Infra",
"path": "ci-pipeline/SKILL.md",
"description": "The CI pipeline: stages, caches, runners and where the minutes go. Read before touching workflow files or diagnosing \"CI is slow\".",
"desc_chars": 130,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 520,
"references": [
"runners.md"
],
"xrefs": [],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "code-review-practice",
"kind": "guide",
"tier": "library",
"domain": "Meta",
"path": "code-review-practice/SKILL.md",
"description": "How I want code reviewed in any repo: read the diff top-down, run it, comment on behaviour before style, and say what you would merge. Use for \"review this\" in any project.",
"desc_chars": 172,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 210,
"references": [],
"xrefs": [],
"usage": {
"total": 1,
"invocations": 1,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "writing-runbooks",
"kind": "guide",
"tier": "always-on",
"domain": "Meta",
"path": "writing-runbooks/SKILL.md",
"description": "How to write a good runbook or gotcha entry: symptom first, the check that proves it, the fix, then what it is easily confused with.",
"desc_chars": 132,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 120,
"references": [],
"xrefs": [
"skills-doctor"
],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "carrier-apis",
"kind": "reference",
"tier": "library",
"domain": "Shop",
"path": "carrier-apis/SKILL.md",
"description": "Reference for the three shipping carriers the shop uses: endpoints, rate limits, tracking webhooks and their quirks.",
"desc_chars": 116,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 480,
"references": [
"rates.md",
"tracking.md"
],
"xrefs": [],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "pricing-and-plans",
"kind": "reference",
"tier": "library",
"domain": "Shop",
"path": "pricing-and-plans/SKILL.md",
"description": "Reference for the shop pricing model: plans, discounts, VAT rules per country and how refunds are calculated.",
"desc_chars": 109,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 260,
"references": [],
"xrefs": [],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "old-deploy-notes",
"tier": "library",
"domain": "Infra",
"path": "old-deploy-notes/SKILL.md",
"description": "Notes from the old VM-based deploy, kept for history. Mostly superseded by infra-map",
"desc_chars": 84,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 340,
"references": [],
"xrefs": [],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
},
{
"name": "scratch-ideas",
"tier": "library",
"domain": "Meta",
"path": "scratch-ideas/SKILL.md",
"description": "Loose ideas and half-finished notes for future skills.",
"desc_chars": 54,
"created": "2026-09-01",
"updated": "2026-11-20",
"lines": 45,
"references": [],
"xrefs": [],
"usage": {
"total": 0,
"invocations": 0,
"reads": 0,
"hosts": {},
"last": ""
},
"visibility": "public"
}
]
},
"/api/context": {
"budget_tokens": 2000,
"entries": [
{
"name": "release-review",
"description": "End-to-end release review for the shop monorepo: the 6-section checklist, a dry-run deploy to staging, then a go/no-go summary. Use when asked to \"review this release\", \"is this ready to ship\" or \"run the release checklist\". ⚠️ Never deploy to production from this skill; it stops at the go/no-go report. Read [[migration-gotchas]] before approving any release that ships a migration.",
"chars": 384,
"tokens_est": 96,
"visibility": "public"
},
{
"name": "checkout-timeout",
"description": "Runbook for \"checkout hangs at payment\" tickets. Root cause is usually a stuck payment consumer, not the web app. ⚠️ 30-second timeouts come from the gateway, not the app, so app logs are a red herring. See [[queue-topology]] for the consumer layout and [[infra-map]] for host access.",
"chars": 284,
"tokens_est": 71,
"visibility": "public"
},
{
"name": "incident-autopsy",
"description": "Runs a blameless incident autopsy: pulls the alert timeline, reconstructs what happened minute by minute, and drafts the write-up. Use when asked to \"do an autopsy\", \"write up the incident\" or \"what happened last night\". Read-only: it never changes alerts or dashboards.",
"chars": 270,
"tokens_est": 68,
"visibility": "public"
},
{
"name": "login-redirect-loop",
"description": "Runbook for \"users bounce back to the login page\" tickets. Covers the three places the session can be dropped: the cookie scope, the CDN cache and the auth callback. Distinct from a real auth outage — check [[cache-traps]] first, a stale session cookie looks identical.",
"chars": 269,
"tokens_est": 67,
"visibility": "public"
},
{
"name": "pr-slop-check",
"description": "Reuse-first review of a PR: hunts reinvented helpers, duplicate implementations and dead code, ranked by lines saved. Use when asked to \"sniff this PR\" or \"is there slop in this diff\". Complements [[release-review]], which owns the checklist.",
"chars": 242,
"tokens_est": 60,
"visibility": "public"
},
{
"name": "infra-map",
"description": "Operational map of the shop infrastructure: hosts, roles, databases, domains, monitoring and backups, with a diagnostic playbook. ⚠️ PROD IS LIVE — treat prod as read-only without explicit permission. Read before touching any server.",
"chars": 233,
"tokens_est": 58,
"visibility": "public"
},
{
"name": "export-missing-rows",
"description": "Runbook for \"the CSV export is missing orders\" tickets. Exports read from the replica, which lags the primary by up to two minutes; rows created in that window silently drop. See [[payments-flow]] for where orders are written.",
"chars": 226,
"tokens_est": 56,
"visibility": "public"
},
{
"name": "local-dev-gotchas",
"description": "Recurring local development traps: the dev server needs a full restart after a new env var, the seed script assumes an empty database, and Docker volumes keep stale node_modules. Read when local behaves differently from CI.",
"chars": 223,
"tokens_est": 56,
"visibility": "public"
},
{
"name": "migration-gotchas",
"description": "Database migration rules for the shop. ⚠️ Never edit a migration that has been applied anywhere; add a new one. Renaming a column needs two deploys. Large backfills must run in batches or they lock the orders table.",
"chars": 215,
"tokens_est": 54,
"visibility": "public"
},
{
"name": "cache-traps",
"description": "Known cache traps: the CDN caches redirects for an hour, session cookies are scoped to the apex domain, and a stale cookie looks exactly like an auth bug. Read before debugging anything that \"works in incognito\".",
"chars": 212,
"tokens_est": 53,
"visibility": "public"
},
{
"name": "skills-doctor",
"description": "Health check for the skills folder: frontmatter lint, bodies over 500 lines, descriptions that are cut off, and listing cost. Report-only — never edits skills. Use when asked to \"check the skills repo\".",
"chars": 202,
"tokens_est": 50,
"visibility": "public"
},
{
"name": "webhook-retry-storm",
"description": "Runbook for duplicate order webhooks. Retry storms show up as duplicate deliveries, not as errors, so dashboards look green. Load before diagnosing any \"customers got two confirmation emails\" ticket.",
"chars": 199,
"tokens_est": 50,
"visibility": "public"
},
{
"name": "email-bounce-spike",
"description": "Runbook for a sudden spike in bounced order emails. Usually a DNS or sender-reputation change, rarely the template. ⚠️ Do not resend in bulk without approval; it makes the reputation problem worse.",
"chars": 197,
"tokens_est": 49,
"visibility": "public"
},
{
"name": "lint-rules",
"description": "Lint conventions for the shop repo: no type assertions, no default exports, no console. ⚠️ Don't disable rules inline; fix the code or raise it. Read before writing any new TypeScript.",
"chars": 184,
"tokens_est": 46,
"visibility": "public"
},
{
"name": "search-results-stale",
"description": "Runbook for \"new products don't show up in search\". The indexer batches every ten minutes; a failed batch is retried only once. Read [[search-indexer]] before reindexing anything.",
"chars": 179,
"tokens_est": 45,
"visibility": "public"
},
{
"name": "queue-topology",
"description": "How the order queues are wired: producers, consumers, dead-letter queues and retry policy. ⚠️ Never purge a dead-letter queue in production. Read before restarting any consumer.",
"chars": 177,
"tokens_est": 44,
"visibility": "public"
},
{
"name": "search-indexer",
"description": "How products reach search: change events, the ten-minute batch indexer, and the reindex job. Includes the numbers: about 40k products, a full reindex takes 25 minutes.",
"chars": 167,
"tokens_est": 42,
"visibility": "public"
},
{
"name": "changelog-writer",
"description": "Writes a user-facing changelog from merged PRs since the last tag, grouped by feature and fix. Use when asked to \"write the changelog\" or \"what shipped this week\".",
"chars": 163,
"tokens_est": 41,
"visibility": "public"
},
{
"name": "writing-runbooks",
"description": "How to write a good runbook or gotcha entry: symptom first, the check that proves it, the fix, then what it is easily confused with.",
"chars": 132,
"tokens_est": 33,
"visibility": "public"
},
{
"name": "observability-map",
"description": "Where every dashboard, alert and log stream lives, and which ones page whom. Read before asking \"is anything broken right now\".",
"chars": 127,
"tokens_est": 32,
"visibility": "public"
},
{
"name": "ci-pipeline",
"description": "The CI pipeline: stages, caches, runners and where the minutes go. Read before touching workflow files or diagnosing \"CI is slow\".",
"chars": 130,
"tokens_est": 32,
"visibility": "public"
},
{
"name": "payments-flow",
"description": "The payment flow end to end, from cart to captured charge, with where each record is written and which service owns it.",
"chars": 119,
"tokens_est": 30,
"visibility": "public"
}
],
"count": 22,
"total_tokens_est": 1133,
"overflow": true,
"dropped_if_enforced": [
"export-missing-rows",
"local-dev-gotchas",
"migration-gotchas",
"cache-traps",
"skills-doctor",
"webhook-retry-storm",
"email-bounce-spike",
"lint-rules",
"search-results-stale",
"queue-topology",
"search-indexer",
"changelog-writer",
"writing-runbooks",
"observability-map",
"ci-pipeline",
"payments-flow"
]
},
"/api/usage": {
"daily": {},
"kinds": {},
"top": [
[
"pr-slop-check",
4
],
[
"release-review",
3
],
[
"incident-autopsy",
3
],
[
"queue-topology",
2
],
[
"infra-map",
2
],
[
"migration-gotchas",
2
],
[
"lint-rules",
2
],
[
"checkout-timeout",
1
],
[
"webhook-retry-storm",
1
],
[
"login-redirect-loop",
1
],
[
"cache-traps",
1
],
[
"export-missing-rows",
1
],
[
"payments-flow",
1
],
[
"code-review-practice",
1
],
[
"email-bounce-spike",
1
],
[
"observability-map",
1
]
],
"dead": [],
"hosts": [
"laptop",
"workstation"
],
"total": 27
},
"/api/timeline": {
"days": 7,
"buckets": {}
},
"/api/papercuts": {
"entries": [],
"weekly": {}
},
"/api/config": {
"prefixes": [],
"skills": [
"release-review",
"incident-autopsy",
"changelog-writer",
"skills-doctor",
"pr-slop-check",
"checkout-timeout",
"login-redirect-loop",
"webhook-retry-storm",
"export-missing-rows",
"search-results-stale",
"email-bounce-spike",
"migration-gotchas",
"cache-traps",
"lint-rules",
"local-dev-gotchas",
"infra-map",
"queue-topology",
"payments-flow",
"observability-map",
"search-indexer",
"ci-pipeline",
"code-review-practice",
"writing-runbooks",
"carrier-apis",
"pricing-and-plans",
"old-deploy-notes",
"scratch-ideas"
],
"personal": []
},
"/api/sessions": {
"active": 0,
"sessions": []
},
"/api/traces": {
"traces": [
{
"id": "a3f9c2e1",
"task": "Checkout hangs at payment for some users, can you look?",
"host": "workstation",
"model": "claude-opus-5-5",
"started": "2026-11-28T09:12:00Z",
"events": [
{
"dt": 13,
"type": "read",
"node": "checkout-timeout",
"file": "SKILL.md"
},
{
"dt": 42,
"type": "read",
"node": "queue-topology",
"file": "SKILL.md"
},
{
"dt": 49,
"type": "ref",
"node": "queue-topology",
"file": "consumers.md"
},
{
"dt": 57,
"type": "read",
"node": "infra-map",
"file": "SKILL.md"
},
{
"dt": 95,
"type": "ref",
"node": "infra-map",
"file": "hosts.md"
}
]
},
{
"id": "b71d04aa",
"task": "review this release before I ship it",
"host": "workstation",
"model": "claude-opus-5-5",
"started": "2026-11-29T15:40:00Z",
"events": [
{
"dt": 13,
"type": "invoke",
"node": "release-review"
},
{
"dt": 51,
"type": "read",
"node": "release-review",
"file": "SKILL.md"
},
{
"dt": 62,
"type": "ref",
"node": "release-review",
"file": "checklist.md"
},
{
"dt": 102,
"type": "read",
"node": "migration-gotchas",
"file": "SKILL.md"
},
{
"dt": 125,
"type": "ref",
"node": "migration-gotchas",
"file": "zero-downtime.md"
},
{
"dt": 164,
"type": "read",
"node": "lint-rules",
"file": "SKILL.md"
}
]
},
{
"id": "c0e5b912",
"task": "users keep bouncing back to the login page",
"host": "workstation",
"model": "claude-sonnet-5-5",
"started": "2026-11-30T08:15:00Z",
"events": [
{
"dt": 8,
"type": "read",
"node": "webhook-retry-storm",
"file": "SKILL.md"
},
{
"dt": 19,
"type": "read",
"node": "login-redirect-loop",
"file": "SKILL.md"
},
{
"dt": 55,
"type": "read",
"node": "cache-traps",
"file": "SKILL.md"
}
]
},
{
"id": "d4a8e330",
"task": "the order export is missing yesterday's orders",
"host": "workstation",
"model": "claude-opus-5-5",
"started": "2026-12-01T10:02:00Z",
"events": [
{
"dt": 33,
"type": "read",
"node": "export-missing-rows",
"file": "SKILL.md"
},
{
"dt": 41,
"type": "read",
"node": "payments-flow",
"file": "SKILL.md"
}
]
},
{
"id": "e92c7f05",
"task": "sniff this PR for slop",
"host": "workstation",
"model": "claude-sonnet-5-5",
"started": "2026-12-01T16:30:00Z",
"events": [
{
"dt": 5,
"type": "invoke",
"node": "pr-slop-check"
},
{
"dt": 38,
"type": "read",
"node": "pr-slop-check",
"file": "SKILL.md"
},
{
"dt": 64,
"type": "ref",
"node": "pr-slop-check",
"file": "patterns.md"
},
{
"dt": 78,
"type": "read",
"node": "lint-rules",
"file": "SKILL.md"
},
{
"dt": 89,
"type": "read",
"node": "code-review-practice",
"file": "SKILL.md"
},
{
"dt": 124,
"type": "ref",
"node": "pr-slop-check",
"file": "report-template.md"
}
]
},
{
"id": "f15b6d87",
"task": "what happened with the email bounces last night?",
"host": "workstation",
"model": "claude-opus-5-5",
"started": "2026-12-02T07:45:00Z",
"events": [
{
"dt": 4,
"type": "invoke",
"node": "incident-autopsy"
},
{
"dt": 39,
"type": "read",
"node": "incident-autopsy",
"file": "SKILL.md"
},
{
"dt": 54,
"type": "ref",
"node": "incident-autopsy",
"file": "timeline-template.md"
},
{
"dt": 74,
"type": "read",
"node": "email-bounce-spike",
"file": "SKILL.md"
},
{
"dt": 96,
"type": "read",
"node": "observability-map",
"file": "SKILL.md"
}
]
}
]
},
"/api/trace-detail": {
"a3f9c2e1": {
"id": "a3f9c2e1",
"task": "Checkout hangs at payment for some users, can you look?",
"host": "workstation",
"model": "claude-opus-5-5",
"started": "2026-11-28T09:12:00Z",
"base_tokens": 18326,
"growth": [
{
"dt": 0,
"input": 18818
},
{
"dt": 13,
"input": 23423
},
{
"dt": 29,
"input": 24162
},
{
"dt": 37,
"input": 24638
},
{
"dt": 51,
"input": 28593
},
{
"dt": 62,
"input": 31933
},
{
"dt": 70,
"input": 32486
},
{
"dt": 81,
"input": 32912
},
{
"dt": 98,
"input": 34024
},
{
"dt": 106,
"input": 34776
},
{
"dt": 114,
"input": 35348
}
],
"skills": {
"queue-topology": {
"est": 6080
},
"infra-map": {
"est": 18050
},
"checkout-timeout": {
"est": 1995
}
}
},
"b71d04aa": {
"id": "b71d04aa",
"task": "review this release before I ship it",
"host": "workstation",
"model": "claude-opus-5-5",
"started": "2026-11-29T15:40:00Z",
"base_tokens": 18716,
"growth": [
{
"dt": 0,
"input": 19386
},
{
"dt": 9,
"input": 20070
},
{
"dt": 22,
"input": 22697
},
{
"dt": 39,
"input": 23119
},
{
"dt": 56,
"input": 23840
},
{
"dt": 71,
"input": 25228
},
{
"dt": 85,
"input": 26171
},
{
"dt": 100,
"input": 27399
},
{
"dt": 113,
"input": 31234
},
{
"dt": 133,
"input": 31902
},
{
"dt": 152,
"input": 32701
},
{
"dt": 161,
"input": 33615
},
{
"dt": 177,
"input": 34928
},
{
"dt": 190,
"input": 36147
}
],
"skills": {
"migration-gotchas": {
"est": 2945
},
"lint-rules": {
"est": 855
},
"release-review": {
"est": 3990
}
}
},
"c0e5b912": {
"id": "c0e5b912",
"task": "users keep bouncing back to the login page",
"host": "workstation",
"model": "claude-sonnet-5-5",
"started": "2026-11-30T08:15:00Z",
"base_tokens": 19494,
"growth": [
{
"dt": 0,
"input": 20650
},
{
"dt": 10,
"input": 26551
},
{
"dt": 20,
"input": 31516
},
{
"dt": 28,
"input": 31974
},
{
"dt": 48,
"input": 32916
},
{
"dt": 61,
"input": 38580
},
{
"dt": 78,
"input": 39897
}
],
"skills": {
"webhook-retry-storm": {
"est": 2280
},
"login-redirect-loop": {
"est": 1520
},
"cache-traps": {
"est": 1330
}
}
},
"d4a8e330": {
"id": "d4a8e330",
"task": "the order export is missing yesterday's orders",
"host": "workstation",
"model": "claude-opus-5-5",
"started": "2026-12-01T10:02:00Z",
"base_tokens": 20264,
"growth": [
{
"dt": 0,
"input": 20755
},
{
"dt": 12,
"input": 22025
},
{
"dt": 31,
"input": 22458
},
{
"dt": 39,
"input": 28186
},
{
"dt": 57,
"input": 29398
},
{
"dt": 69,
"input": 30488
}
],
"skills": {
"payments-flow": {
"est": 3610
},
"export-missing-rows": {
"est": 1140
}
}
},
"e92c7f05": {
"id": "e92c7f05",
"task": "sniff this PR for slop",
"host": "workstation",
"model": "claude-sonnet-5-5",
"started": "2026-12-01T16:30:00Z",
"base_tokens": 18421,
"growth": [
{
"dt": 0,
"input": 18841
},
{
"dt": 11,
"input": 24675
},
{
"dt": 21,
"input": 25482
},
{
"dt": 35,
"input": 26582
},
{
"dt": 50,
"input": 27047
},
{
"dt": 60,
"input": 28266
},
{
"dt": 74,
"input": 29135
},
{
"dt": 84,
"input": 35471
},
{
"dt": 100,
"input": 39561
},
{
"dt": 113,
"input": 40640
},
{
"dt": 124,
"input": 41249
},
{
"dt": 133,
"input": 41909
},
{
"dt": 143,
"input": 42684
}
],
"skills": {
"lint-rules": {
"est": 855
},
"pr-slop-check": {
"est": 1330
},
"code-review-practice": {
"est": 1995
}
}
},
"f15b6d87": {
"id": "f15b6d87",
"task": "what happened with the email bounces last night?",
"host": "workstation",
"model": "claude-opus-5-5",
"started": "2026-12-02T07:45:00Z",
"base_tokens": 17955,
"growth": [
{
"dt": 0,
"input": 18263
},
{
"dt": 10,
"input": 23173
},
{
"dt": 23,
"input": 24125
},
{
"dt": 33,
"input": 25480
},
{
"dt": 50,
"input": 25890
},
{
"dt": 65,
"input": 26993
},
{
"dt": 79,
"input": 31534
},
{
"dt": 88,
"input": 32820
},
{
"dt": 106,
"input": 36687
},
{
"dt": 117,
"input": 37124
}
],
"skills": {
"incident-autopsy": {
"est": 1710
},
"email-bounce-spike": {
"est": 855
},
"observability-map": {
"est": 2090
}
}
}
}
};
