---
name: deploy-runbook
description: Diagnose and fix a failed rollout of the example web app (image pull errors, crash loops, stuck rollouts). Use when a deploy did not come up healthy.
metadata:
  kind: runbook
created: 2026-11-30
updated: 2026-11-30
---

# Deploy runbook

1. Pull errors: check the registry credentials the cluster uses, not the ones your shell uses.
2. Crash loop: read the previous container's logs, not the current one.
3. Stuck rollout: compare the new pod's readiness probe path with what the app actually serves.
4. Roll back by re-deploying the last good tag; never edit the running pod.
