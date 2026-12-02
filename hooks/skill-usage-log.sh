#!/usr/bin/env bash
# Usage log: every Skill invocation + every library SKILL.md Read.
# install-usage-hook.sh copies it to ~/.claude/hooks/ and registers it in settings.json.
# Must never block or fail the tool call: all errors swallowed, always exit 0.
export PATH=/usr/local/bin:/usr/bin:/bin
LOG="$HOME/.claude/skill-usage.local.log"
input=$(cat 2>/dev/null) || exit 0
j(){ printf '%s' "$input" | jq -r "$1 // empty" 2>/dev/null; }
tool=$(j '.tool_name')
sid=$(j '.session_id' | cut -c1-8)
name=""; kind=""
if [ "$tool" = "Skill" ]; then
  name=$(j '.tool_input.skill'); kind="invoke"
elif [ "$tool" = "Read" ]; then
  p=$(j '.tool_input.file_path')
  case "$p" in
    */skills/library/*SKILL.md)
      rest=${p#*skills/library/}
      name=${rest#*/}; name=${name%%/*}; kind="read-library" ;;
  esac
fi
if [ -n "$name" ] && [ -n "$kind" ]; then
  printf '%s\t%s\t%s\t%s\t%s\n' "$(date -u +%FT%TZ)" "$(hostname -s)" "$sid" "$kind" "$name" >> "$LOG" 2>/dev/null
fi
exit 0
