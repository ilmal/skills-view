---
name: api-gateway-map
description: How the example API gateway is wired - which upstream serves which route, where config lives, how TLS terminates. Read before touching routing or adding a service.
metadata:
  kind: map
created: 2026-11-30
updated: 2026-11-30
---

# API gateway map

⚠ READ FIRST: routes are matched longest-prefix-first; a new catch-all shadows nothing, a new prefix can shadow an old one.

1. Edge: TLS terminates at the gateway; upstreams speak plain HTTP on the private network.
2. Routes: see `references/routes.md` for the table of prefix → upstream.
3. Config lives in one file; reload is graceful, restart is not.
