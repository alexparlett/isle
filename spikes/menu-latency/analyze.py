#!/usr/bin/env python3
"""Press to menu on screen from a probe log: analyze.py MODE LOG.

The menu's frame is the parent's second commit after the press (overlay: ContextMenu sizes
its room on the first), the menu window's mapping commit (fresh), or the kept window's first
commit (kept). It is on screen at the first vblank after a render that started after it.
"""
import statistics
import sys

mode, path = sys.argv[1], sys.argv[2]
rows = []
for line in open(path):
    t, what, *rest = line.split(maxsplit=2)
    rows.append((int(t), what, rest[0].strip() if rest else ""))
rows.sort()

out = []
for i, (t, what, detail) in enumerate(rows):
    if what != "press":
        continue
    later = [r for r in rows[i + 1:] if r[0] - t < 500_000]
    nxt = next((r for r in later if r[1] == "press"), None)
    if nxt:
        later = [r for r in later if r[0] < nxt[0]]
    app = next((r for r in later if r[1] == "app_press"), None)
    if not app or app[2] != "open":
        continue
    if mode == "overlay":
        commits = [r for r in later if r[1] == "commit" and "spike-parent" in r[2] and r[0] > app[0]]
        target = commits[1] if len(commits) > 1 else None
    elif mode == "fresh":
        target = next((r for r in later if r[1] == "map" and r[0] > app[0]), None)
    else:
        target = next((r for r in later if r[1] == "commit" and "spike-menu" in r[2] and r[0] > app[0]), None)
    if not target:
        continue
    render = next((r for r in later if r[1] == "render_start" and r[0] > target[0]), None)
    if not render:
        continue
    vblank = next((r for r in later if r[1] == "vblank" and r[0] > render[0]), None)
    if not vblank:
        continue
    out.append(((app[0] - t) / 1000, (target[0] - t) / 1000, (vblank[0] - t) / 1000))

if not out:
    sys.exit("no trials")
for k, name in enumerate(["app sees press", "menu frame committed", "menu on screen"]):
    v = sorted(o[k] for o in out)
    print(f"{mode:8} {name:22} n={len(v):3} p50={statistics.median(v):6.1f} ms  p90={v[int(len(v) * 0.9) - 1]:6.1f}  max={v[-1]:6.1f}")
vb = [b - a for (a, _, _), (b, _, _) in zip(rows, rows[1:])]
