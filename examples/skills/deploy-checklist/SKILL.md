---
name: deploy-checklist
description: Ship a change to the example web app end to end - build, push the image, roll out, verify. Use whenever the user says deploy, ship, release or roll out for the web app.
metadata:
  kind: skill
created: 2026-11-30
updated: 2026-11-30
---

# Deploy checklist

Always-on example: a task Claude runs from start to finish.

1. Run the test suite; stop on any failure.
2. Build the image with a unique tag (a reused tag makes the rollout a no-op).
3. Push, then roll out and wait for the rollout to report ready.
4. Verify the health endpoint returns the new version string.
5. If anything fails, follow `deploy-runbook` (library/web) instead of improvising.
