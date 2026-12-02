---
name: webapp-gotchas
description: Traps specific to the example web app that have bitten before - cache headers, migrations, env loading order. Read before changing build, cache or database code in that repo.
metadata:
  kind: gotcha
created: 2026-11-30
updated: 2026-11-30
---

# Web app gotchas

- Migrations run on boot; two replicas booting at once race. Scale to one before a schema change.
- `.env.local` overrides `.env` only in dev; production reads the platform's env, nothing else.
- Hashed assets are cached forever; never reuse a filename for changed content.
