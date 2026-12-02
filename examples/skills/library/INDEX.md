# Library — skills not listed in sessions

Scan this index when no always-on skill matches; Read the SKILL.md path and follow it.

- **api-gateway-map** — How the example API gateway is wired - which upstream serves which route, where config lives, how TLS terminates. Read before touching routing or adding a service.
  `library/web/api-gateway-map/SKILL.md`
- **code-review-guide** — How to review a change in any repo - what to check first, how to word findings, when to block. Use when asked to review a diff or a pull request.
  `library/web/code-review-guide/SKILL.md`
- **deploy-runbook** — Diagnose and fix a failed rollout of the example web app (image pull errors, crash loops, stuck rollouts). Use when a deploy did not come up healthy.
  `library/web/deploy-runbook/SKILL.md`
- **http-status-reference** — Reference for HTTP status codes and which one an API should return in common cases. Use when designing or debugging API responses.
  `library/web/http-status-reference/SKILL.md`
- **webapp-gotchas** — Traps specific to the example web app that have bitten before - cache headers, migrations, env loading order. Read before changing build, cache or database code in that repo.
  `library/web/webapp-gotchas/SKILL.md`
