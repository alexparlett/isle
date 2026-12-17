#!/usr/bin/env bash
# cost.sh <label> <electron flags>: launches the cost page, types 40 keys, prints latency and total PSS.
S=/tmp/claude-1000/s/979397369515/scratchpad; label=$1; shift
$S/g.sh "pkill -f '^/usr/lib/electron'; sleep 1; cd /tmp/probe; setsid nohup electron $* /tmp/probe/cost > cost-$label.log 2>&1 & for i in \$(seq 40); do grep -q 'PROBE loaded' cost-$label.log 2>/dev/null && break; sleep 0.5; done; sleep 3; echo loaded"
for i in $(seq 40); do python3 /home/alexparlett/Development/hyprland/dev/vm-qmp.py key $(printf "%s" abcdefghij | cut -c$(( (i-1)%10+1 ))) >/dev/null; sleep 0.15; done
sleep 2
$S/g.sh "echo == $label; grep -a 'PROBE latency' /tmp/probe/cost-$label.log; t=0; for p in \$(pgrep -f '^/usr/lib/electron'); do v=\$(awk '/^Pss:/{print \$2}' /proc/\$p/smaps_rollup 2>/dev/null); t=\$((t+\${v:-0})); done; echo pss_kib \$t"
