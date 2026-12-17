#!/usr/bin/env bash
# run.sh <name> <command...>: starts a probe client in the guest, types the sequence, prints what it saw.
S=/tmp/claude-1000/s/979397369515/scratchpad; n=$1; shift
$S/g.sh "pkill -f '^python3 (gtk|qt)'; pkill -x qt6; pkill -x electron; pkill -x chromium; pkill -f '^/usr/lib/electron'; pkill -f '^/usr/lib/chromium'; cd /tmp/probe; $* > $n.log 2> $n.wl & sleep ${WAIT:-4}; echo started"
[ -n "$CLICK" ] && { python3 /home/alexparlett/Development/hyprland/dev/vm-qmp.py move $CLICK >/dev/null; python3 /home/alexparlett/Development/hyprland/dev/vm-qmp.py click $CLICK >/dev/null; sleep 0.5; }
$S/seq.sh; sleep 1
$S/g.sh "grep -aE '^(email|password|text) |PROBE' /tmp/probe/$n.log /tmp/probe/$n.wl | tail -12; grep -a 'zwp_text_input_v3' /tmp/probe/$n.wl | grep -aE 'set_content_type|set_cursor_rectangle|enable|disable|commit_string|preedit' | awk '{\$1=\"\";\$2=\"\";\$3=\"\"; print}' | sort | uniq -c | sort -rn | head -12"
