"""Deneme için sahte masaüstü portalı: hazır resmi verir, kaydetme yerini kendisi seçer."""
import sys, dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
from urllib.parse import quote
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus(); name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus)
B = "org.freedesktop.portal."
class Req(dbus.service.Object):
    @dbus.service.signal(B + "Request", signature="ua{sv}")
    def Response(self, code, results): pass
class Desk(dbus.service.Object):
    def answer(self, sender, o, r):
        p = "/org/freedesktop/portal/desktop/request/%s/%s" % (sender[1:].replace(".", "_"), o["handle_token"])
        q = Req(bus, p); GLib.timeout_add(100, lambda: q.Response(dbus.UInt32(0), r)); return dbus.ObjectPath(p)
    @dbus.service.method(B + "Screenshot", in_signature="sa{sv}", out_signature="o", sender_keyword="s")
    def Screenshot(self, w, o, s=None): return self.answer(s, o, {"uri": "file://" + quote(sys.argv[1])})
    @dbus.service.method(B + "FileChooser", in_signature="ssa{sv}", out_signature="o", sender_keyword="s")
    def SaveFile(self, w, t, o, s=None): return self.answer(s, o, {"uris": dbus.Array(["file://" + quote(sys.argv[2])], signature="s")})
Desk(bus, "/org/freedesktop/portal/desktop")
GLib.MainLoop().run()
