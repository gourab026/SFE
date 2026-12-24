#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Reads and drives the windows of a session through AT-SPI, for scripts/fedora-desktop.sh.

fedora-desktop-guest.py dump
fedora-desktop-guest.py wait|click|absent NAME [ROLE]   (click takes the whole name)
fedora-desktop-guest.py value NAME
fedora-desktop-guest.py chooser FOLDER
"""

import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib


def walk(node, depth=0):
    if node is None or depth > 60:
        return
    yield node, depth
    for index in range(node.get_child_count()):
        yield from walk(node.get_child_at_index(index), depth + 1)


def showing(node):
    return node.get_state_set().contains(Atspi.StateType.SHOWING)


def find(name, role=None, timeout=30, exact=False):
    """The first visible node whose name starts with, or with `exact` is, `name`."""
    deadline = time.monotonic() + timeout
    while True:
        try:
            for node, _ in walk(Atspi.get_desktop(0)):
                if (
                    ((node.get_name() or "") == name if exact else (node.get_name() or "").startswith(name))
                    and (role is None or node.get_role_name() == role)
                    and showing(node)
                ):
                    return node
        except GLib.Error:
            pass  # A widget went away while it was read.
        if time.monotonic() > deadline:
            return None
        time.sleep(0.5)


def require(name, role=None, exact=False):
    node = find(name, role, exact=exact)
    if node is None:
        dump()
        sys.exit(f"no {role or 'widget'} named {name!r}")
    return node


def click(node):
    """Activates the node, or the nearest parent that can be activated."""
    while node is not None:
        action = node.get_action_iface()
        if action is not None and Atspi.Action.get_n_actions(node) > 0:
            Atspi.Action.do_action(node, 0)
            return
        node = node.get_parent()
    sys.exit("the widget offers no action")


def dump():
    for node, depth in walk(Atspi.get_desktop(0)):
        try:
            if depth < 2 or showing(node):
                print(f"{'  ' * depth}{node.get_role_name()} {node.get_name()!r}")
        except GLib.Error:
            pass


def chooser(folder):
    """Asks the desktop portal to open a file, and prints what it answers."""
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    loop = GLib.MainLoop()
    answer = []

    def responded(*arguments):
        answer.append(arguments[5].unpack())
        loop.quit()

    bus.signal_subscribe(
        "org.freedesktop.portal.Desktop",
        "org.freedesktop.portal.Request",
        "Response",
        None,
        None,
        Gio.DBusSignalFlags.NONE,
        responded,
    )
    options = {"current_folder": GLib.Variant("ay", folder.encode() + b"\0")}
    bus.call_sync(
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.FileChooser",
        "OpenFile",
        GLib.Variant("(ssa{sv})", ("", "SFE test", options)),
        None,
        Gio.DBusCallFlags.NONE,
        30000,
        None,
    )
    GLib.timeout_add_seconds(120, loop.quit)
    loop.run()
    print(answer[0] if answer else "no response", flush=True)


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    command, *arguments = sys.argv[1:]
    Atspi.init()
    if command == "dump":
        dump()
    elif command == "wait":
        require(*arguments)
    elif command == "absent":
        if find(*arguments, timeout=2) is not None:
            sys.exit(f"{arguments[0]!r} is showing")
    elif command == "click":
        click(require(*arguments, exact=True))
    elif command == "value":
        print(Atspi.Value.get_current_value(require(*arguments)))
    elif command == "chooser":
        chooser(arguments[0])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
