#!/usr/bin/env bash
# Per-machine installer: add the 15-min usage-ship cron line. Idempotent.
set -e
export PATH=/usr/local/bin:/usr/bin:/bin
HUB="${1:?usage: install-usage-cron.sh <ssh-host-of-central-log>}"
SHIP="$(cd "$(dirname "$0")" && pwd)/usage-ship.sh"
LINE="*/15 * * * * SKILLS_USAGE_HUB=$HUB $SHIP >> \$HOME/.claude/.usage-ship.log 2>&1"
if crontab -l 2>/dev/null | grep -qF 'usage-ship.sh'; then
  echo "usage-ship cron already installed"
  exit 0
fi
(crontab -l 2>/dev/null; echo "$LINE") | crontab -
echo "usage-ship cron installed"
