# Prints each focused accessible's role, name and extents (window and screen coordinates).
import gi, time, sys
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib
def on(ev):
    if not ev.detail1: return
    o = ev.source
    try:
        app = o.get_application().get_name()
        role = o.get_role_name(); name = o.get_name()
        w = o.get_extents(Atspi.CoordType.WINDOW); s = o.get_extents(Atspi.CoordType.SCREEN)
        try: p = o.get_extents(Atspi.CoordType.PARENT)
        except Exception as e: p = None
        st = o.get_state_set(); prot = st.contains(Atspi.StateType.EDITABLE)
        print(f"{time.time():.3f} app={app!r} role={role!r} name={name!r} editable={prot} window=({w.x},{w.y},{w.width},{w.height}) screen=({s.x},{s.y},{s.width},{s.height})", flush=True)
    except Exception as e:
        print("error", e, flush=True)
l = Atspi.EventListener.new(on)
l.register("object:state-changed:focused")
Atspi.event_main()
