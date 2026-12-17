# Finds the app named argv[1] on the AT-SPI desktop, walks its tree, then prints the focused text object's extents.
import gi, sys, time
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
want = sys.argv[1]
d = Atspi.get_desktop(0)
def walk(o, depth=0, out=None):
    out = out if out is not None else []
    try: n = o.get_child_count()
    except Exception: return out
    for i in range(n):
        try: c = o.get_child_at_index(i)
        except Exception: continue
        if c is None: continue
        out.append(c)
        if depth < 30: walk(c, depth + 1, out)
    return out
for i in range(d.get_child_count()):
    a = d.get_child_at_index(i)
    if a and a.get_name() == want:
        t0 = time.time(); nodes = walk(a); print("first walk nodes", len(nodes), f"{time.time()-t0:.2f}s", flush=True)
        time.sleep(2)
        t0 = time.time(); nodes = walk(a); print("second walk nodes", len(nodes), f"{time.time()-t0:.2f}s", flush=True)
        for c in nodes:
            try:
                if c.get_state_set().contains(Atspi.StateType.FOCUSED):
                    e = c.get_extents(Atspi.CoordType.WINDOW); print("focused", c.get_role_name(), c.get_name(), (e.x, e.y, e.width, e.height))
            except Exception: pass
