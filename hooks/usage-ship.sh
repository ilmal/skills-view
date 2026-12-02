#!/usr/bin/env bash
# Ship new local usage-log lines to a central log on $SKILLS_USAGE_HUB (an ssh host).
# Cron every 15 min. Offset-cursor based so a
# failed ship retries next tick; only complete lines are shipped.
export PATH=/usr/local/bin:/usr/bin:/bin
HUB="${SKILLS_USAGE_HUB:-}"
[ -n "$HUB" ] || exit 0
LOCAL="$HOME/.claude/skill-usage.local.log"
CURSOR="$HOME/.claude/skill-usage.shipped"
LOCK="$HOME/.claude/.usage-ship.lock"
exec 9>"$LOCK" || exit 0
flock -n 9 || exit 0
[ -f "$LOCAL" ] || exit 0
total=$(stat -c%s "$LOCAL" 2>/dev/null) || exit 0
[ "$total" -gt 0 ] || exit 0
shipped=$(cat "$CURSOR" 2>/dev/null || echo 0)
# Log was truncated/rotated underneath us -> start over.
[ "$shipped" -gt "$total" ] && shipped=0
# Offset of the end of the last COMPLETE line (never ship a half-written line).
endnl=$(awk '{o+=length($0)+1} END{print o-length($0)-1}' "$LOCAL")
[ -z "$endnl" ] && endnl=0
if [ "$endnl" -gt "$shipped" ]; then
  tail -c +"$((shipped+1))" "$LOCAL" | ssh -o BatchMode=yes -o ConnectTimeout=8 "$HUB" 'cat >> ~/.claude/skill-usage.log' \
    && printf '%s' "$endnl" > "$CURSOR"
fi
exit 0
