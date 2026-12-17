import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib
def act(app):
    w = Gtk.ApplicationWindow(application=app, title="probe-gtk4"); w.set_default_size(500, 200)
    b = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
    for m in ("top","bottom","start","end"): getattr(b, f"set_margin_{m}")(40)
    e = Gtk.Entry(); e.set_input_purpose(Gtk.InputPurpose.EMAIL); e.set_placeholder_text("email")
    p = Gtk.PasswordEntry(); p.set_property("placeholder-text", "password")
    for n, x in (("email", e), ("password", p)):
        x.connect("changed", lambda x, n=n: print(n, repr(x.get_text()), flush=True)); b.append(x)
    w.set_child(b); w.present()
a = Gtk.Application(application_id="io.probe.Gtk4"); a.connect("activate", act); a.run()
