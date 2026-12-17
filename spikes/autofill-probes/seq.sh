#!/usr/bin/env bash
# Types the probe sequence into the focused field: ab, dead acute + e, compose o c, Tab, x1.
q() { python3 /home/alexparlett/Development/hyprland/dev/vm-qmp.py "$@" >/dev/null; sleep 0.3; }
q key a; q key b; q key apostrophe; q key e; q key ctrl_r; q key o; q key c; q key tab; q key x; q key 1
