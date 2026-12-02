---
name: code-review-guide
description: How to review a change in any repo - what to check first, how to word findings, when to block. Use when asked to review a diff or a pull request.
metadata:
  kind: guide
created: 2026-11-30
updated: 2026-11-30
---

# Code review guide

1. Read the stated intent first; review against it, not against your taste.
2. Correctness before style: inputs, error paths, concurrency, data loss.
3. Each finding names a concrete failure scenario, or it is a nit.
4. Block only on bugs and broken contracts.
