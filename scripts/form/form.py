"""A practice form. Save writes /tmp/saved.json, so that it can be proved what really happened."""
import json

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk  # noqa: E402

window = Gtk.Window(title="New delivery")
window.set_default_size(420, 420)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, margin=14)
window.add(box)
fields = {}
for name in ("Name", "Day", "Message", "Phone"):
    label = Gtk.Label(label=name, xalign=0)
    fields[name] = Gtk.Entry()
    fields[name].get_accessible().set_name(name)
    label.set_mnemonic_widget(fields[name])
    box.add(label)
    box.add(fields[name])
urgent = Gtk.CheckButton(label="Urgent")
state = Gtk.Label(label="Not saved", xalign=0)


def save(_):
    with open("/tmp/saved.json", "w") as f:
        json.dump({k: v.get_text() for k, v in fields.items()} | {"Urgent": urgent.get_active()}, f)
    state.set_text("Saved")


def clear(_):
    for entry in fields.values():
        entry.set_text("")
    urgent.set_active(False)
    state.set_text("Not saved")


box.add(urgent)
for text, action in (("Save", save), ("Clear", clear)):
    button = Gtk.Button(label=text)
    button.connect("clicked", action)
    box.add(button)
box.add(state)
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
