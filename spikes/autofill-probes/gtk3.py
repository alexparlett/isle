import gi, sys
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk
w = Gtk.Window(title="probe-gtk3"); w.set_default_size(500, 200)
b = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12, margin=40)
e = Gtk.Entry(); e.set_input_purpose(Gtk.InputPurpose.EMAIL); e.set_placeholder_text("email")
p = Gtk.Entry(); p.set_visibility(False); p.set_input_purpose(Gtk.InputPurpose.PASSWORD); p.set_placeholder_text("password")
for n, x in (("email", e), ("password", p)):
    x.connect("changed", lambda x, n=n: print(n, repr(x.get_text()), flush=True)); b.add(x)
w.add(b); w.connect("destroy", Gtk.main_quit); w.show_all(); Gtk.main()
