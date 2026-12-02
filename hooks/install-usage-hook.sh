#!/usr/bin/env bash
# Per-machine installer: copy the usage hook into ~/.claude/hooks/ and
# register it in settings.json (PreToolUse, matcher Skill|Read). Idempotent.
set -e
export PATH=/usr/local/bin:/usr/bin:/bin
SRC="$(dirname "$0")/skill-usage-log.sh"
CMD="$HOME/.claude/hooks/skill-usage-log.sh"
S="$HOME/.claude/settings.json"
command -v jq >/dev/null || { echo "jq missing"; exit 1; }
[ -f "$S" ] || { echo "no settings.json at $S"; exit 1; }
mkdir -p "$HOME/.claude/hooks"
cp "$SRC" "$CMD"
chmod 755 "$CMD"
if jq -e --arg c "$CMD" 'any(.hooks.PreToolUse[]?; .hooks[]?.command == $c)' "$S" >/dev/null 2>&1; then
  echo "hook already registered"
  exit 0
fi
cp "$S" "$S.bak-usage-hook-$(date +%F-%H%M)"
jq --arg c "$CMD" '.hooks.PreToolUse = ((.hooks.PreToolUse // []) + [{matcher: "Skill|Read", hooks: [{type: "command", command: $c, timeout: 10, statusMessage: "skill usage log"}]}])' "$S" > "$S.tmp"
jq -e . "$S.tmp" >/dev/null
mv "$S.tmp" "$S"
echo "hook registered (backup: $S.bak-usage-hook-*)"
