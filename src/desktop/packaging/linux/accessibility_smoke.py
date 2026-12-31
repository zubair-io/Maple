#!/usr/bin/env python3
"""Check real Maple AT-SPI browse/edit/undo on a live Wayland session (#4317, #6786).

Requires dbus-python. Temporarily enables accessibility and restores its prior
setting. Only the owned Maple process and a private synthetic fixture are used.
"""

import argparse
import os
import subprocess
import tempfile
import time
import xml.etree.ElementTree as ET
from pathlib import Path

import dbus

ACCESSIBLE = "org.a11y.atspi.Accessible"
PROPERTIES = "org.freedesktop.DBus.Properties"
ACTION = "org.a11y.atspi.Action"
VALUE = "org.a11y.atspi.Value"

STATE_NAMES = (
    "invalid",
    "active",
    "armed",
    "busy",
    "checked",
    "collapsed",
    "defunct",
    "editable",
    "enabled",
    "expandable",
    "expanded",
    "focusable",
    "focused",
    "has-tooltip",
    "horizontal",
    "iconified",
    "modal",
    "multi-line",
    "multiselectable",
    "opaque",
    "pressed",
    "resizable",
    "selectable",
    "selected",
    "sensitive",
    "showing",
    "single-line",
    "stale",
    "transient",
    "vertical",
    "visible",
    "manages-descendants",
    "indeterminate",
    "required",
    "truncated",
    "animated",
    "invalid-entry",
    "supports-autocompletion",
    "selectable-text",
    "is-default",
    "visited",
    "checkable",
    "has-popup",
    "read-only",
)

ENABLED_STATE = STATE_NAMES.index("enabled")
SELECTED_STATE = STATE_NAMES.index("selected")
# AT-SPI role 37 is PageTab, used for the Color/Light group buttons;
# only the active group's button carries the `selected` state.
GROUP_BUTTON_ROLE = 37


def is_enabled(states):
    return ENABLED_STATE in states


def is_selected(states):
    return SELECTED_STATE in states


def is_selected_group(name, role, states, label):
    """True only for the named group's button, selected, in its tab role.

    A panel click is acknowledged on dispatch, before the replacement panel
    renders, so an enabled Exposure slider may still belong to the previous
    Light panel. Gating on this state, not just on enabled Exposure, proves
    the requested panel transition actually rendered.
    """
    return name == label and role == GROUP_BUTTON_ROLE and is_selected(states)


def decode_state_set(words):
    """AT-SPI `Accessible.GetState` returns the state set as a bitfield of
    uint32 words (`au`): state N is bit N % 32 of word N // 32."""
    return [
        index * 32 + bit
        for index, word in enumerate(words)
        for bit in range(32)
        if int(word) >> bit & 1
    ]


def node_states(accessible):
    return decode_state_set(accessible.GetState())


def format_tree(records):
    lines = ["Owned Maple AT-SPI tree (path, name, role, states, actions, interfaces):"]
    for record in records:
        states = ", ".join(
            STATE_NAMES[state] if 0 <= state < len(STATE_NAMES) else str(state)
            for state in record["states"]
        )
        lines.append(
            f"{'  ' * record['depth']}{record['path']} "
            f"name={record['name']!r} role={record['role']} "
            f"states=[{states}] actions=[{', '.join(record['actions'])}] "
            f"interfaces=[{', '.join(record['interfaces'])}]"
        )
    return "\n".join(lines)


def wait_for(check, process, description):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"Maple exited with {process.returncode}")
        try:
            result = check()
        except dbus.DBusException as error:
            # A frame may replace a loading thumbnail between tree reads.
            if error.get_dbus_name() != "org.freedesktop.DBus.Error.UnknownObject":
                raise
            result = None
        if result:
            return result
        time.sleep(0.1)
    raise RuntimeError(f"Accessibility check timed out waiting for {description}")


def exposure_value(path):
    if not path.exists():
        return None
    for element in ET.fromstring(path.read_bytes()).iter():
        value = element.attrib.get(
            "{http://ns.adobe.com/camera-raw-settings/1.0/}Exposure2012"
        )
        if value is not None:
            return float(value)
    # Maple's canonical sidecar omits default-valued develop fields.
    return 0.0


FILM_LOOK = ("color_negative_kodak_portra_400", "Kodak Portra 400")


def film_look(path):
    if not path.exists():
        return None
    for element in ET.fromstring(path.read_bytes()).iter():
        value = element.attrib.get("{http://ns.justmaple.app/photo/1.0/}FilmLook")
        if value is not None:
            return value
        if element.tag == "{http://ns.justmaple.app/photo/1.0/}FilmLook":
            return element.text
    return ""


def inspect(binary):
    if not os.environ.get("WAYLAND_DISPLAY"):
        raise RuntimeError("This check requires a live Wayland desktop session")
    fixture = Path(__file__).resolve().parents[4] / (
        "src/apple/MapleUITests/Fixtures/synthetic/grey-l018-rggb.dng"
    )
    original_bytes = fixture.read_bytes()
    session = dbus.SessionBus()
    status = dbus.Interface(
        session.get_object("org.a11y.Bus", "/org/a11y/bus"), PROPERTIES
    )
    original_enabled = status.Get("org.a11y.Status", "IsEnabled")
    process = None
    try:
        status.Set("org.a11y.Status", "IsEnabled", dbus.Boolean(True))
        address = dbus.Interface(
            session.get_object("org.a11y.Bus", "/org/a11y/bus"), "org.a11y.Bus"
        ).GetAddress()
        bus = dbus.bus.BusConnection(str(address))
        daemon = dbus.Interface(
            bus.get_object("org.freedesktop.DBus", "/org/freedesktop/DBus"),
            "org.freedesktop.DBus",
        )
        registry = dbus.Interface(
            bus.get_object(
                "org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root"
            ),
            ACCESSIBLE,
        )
        with tempfile.TemporaryDirectory(
            prefix="maple-accessibility-smoke-"
        ) as directory:
            root = Path(directory)
            photos = root / "photos"
            photos.mkdir()
            photo = photos / "grey.dng"
            photo.write_bytes(original_bytes)
            environment = os.environ.copy()
            environment.pop("DISPLAY", None)
            with (root / "launch.log").open("w+") as log:
                process = subprocess.Popen(
                    [str(binary), str(photo)],
                    cwd=root,
                    env=environment,
                    stdout=log,
                    stderr=log,
                )

                def own_application():
                    for name, path in registry.GetChildren():
                        try:
                            if (
                                int(daemon.GetConnectionUnixProcessID(name))
                                == process.pid
                            ):
                                return str(name), str(path)
                        except dbus.DBusException:
                            continue
                    return None

                name, app_path = wait_for(
                    own_application, process, "the owned Maple application"
                )

                def nodes():
                    records = []
                    seen = set()

                    def walk(path):
                        if path in seen:
                            return
                        seen.add(path)
                        obj = bus.get_object(name, path, introspect=False)
                        accessible = dbus.Interface(obj, ACCESSIBLE)
                        properties = dbus.Interface(obj, PROPERTIES)
                        records.append(
                            {
                                "object": obj,
                                "name": str(properties.Get(ACCESSIBLE, "Name")),
                                "role": int(accessible.GetRole()),
                                "interfaces": [
                                    str(v) for v in accessible.GetInterfaces()
                                ],
                            }
                        )
                        for child_name, child_path in accessible.GetChildren():
                            if str(child_name) != name:
                                raise RuntimeError(
                                    "Maple tree references another application"
                                )
                            walk(str(child_path))

                    walk(app_path)
                    return records

                def named(label, interface, role=None):
                    return next(
                        (
                            node["object"]
                            for node in nodes()
                            if node["name"] == label
                            and interface in node["interfaces"]
                            and (role is None or node["role"] == role)
                        ),
                        None,
                    )

                def selected_group(label):
                    return any(
                        is_selected_group(
                            node["name"],
                            node["role"],
                            node_states(dbus.Interface(node["object"], ACCESSIBLE)),
                            label,
                        )
                        for node in nodes()
                    )

                def tree_dump():
                    records = []
                    seen = set()

                    def query(getter, fallback):
                        try:
                            return getter()
                        except dbus.DBusException:
                            return fallback

                    def walk(path, depth):
                        if path in seen:
                            return
                        seen.add(path)
                        obj = bus.get_object(name, path, introspect=False)
                        accessible = dbus.Interface(obj, ACCESSIBLE)
                        properties = dbus.Interface(obj, PROPERTIES)
                        record = {
                            "path": path,
                            "depth": depth,
                            "name": query(
                                lambda: str(properties.Get(ACCESSIBLE, "Name")),
                                "<unavailable>",
                            ),
                            "role": query(lambda: int(accessible.GetRole()), -1),
                            "interfaces": query(
                                lambda: [str(v) for v in accessible.GetInterfaces()],
                                [],
                            ),
                            "states": query(
                                lambda: node_states(accessible),
                                [],
                            ),
                            "actions": [],
                        }
                        records.append(record)
                        if ACTION in record["interfaces"]:
                            record["actions"] = query(
                                lambda: [
                                    str(action[0])
                                    for action in dbus.Interface(
                                        obj, ACTION
                                    ).GetActions()
                                ],
                                ["<unavailable>"],
                            )
                        for child_name, child_path in accessible.GetChildren():
                            if str(child_name) != name:
                                raise RuntimeError(
                                    "Maple tree references another application"
                                )
                            walk(str(child_path), depth + 1)

                    try:
                        walk(app_path, 0)
                    except (dbus.DBusException, RuntimeError) as error:
                        records.append(
                            {
                                "path": "<tree walk stopped>",
                                "depth": 0,
                                "name": repr(error),
                                "role": -1,
                                "interfaces": [],
                                "states": [],
                                "actions": [],
                            }
                        )
                    return format_tree(records)

                def click(label):
                    def invoke():
                        obj = named(label, ACTION)
                        if obj is None:
                            return False
                        actions = dbus.Interface(obj, ACTION)
                        for index, action in enumerate(actions.GetActions()):
                            if str(action[0]) == "click":
                                return bool(actions.DoAction(index))
                        raise RuntimeError(f"No click action for {label}")

                    wait_for(invoke, process, f"the click on {label!r}")

                try:
                    # AT-SPI role 23 is Frame; role 51 is Slider (52 is SpinButton).
                    # Opening a photo shows it in Preview, named in the window's own tree.
                    wait_for(
                        lambda: any(node["role"] == 23 for node in nodes()),
                        process,
                        "the Maple frame",
                    )
                    click("Edit photo")
                    # The open group's own button folds the panel, so arrive from another.
                    # DoAction acknowledges dispatch before the new panel renders,
                    # so wait for each group's `selected` state before clicking
                    # on, or editing from, the next panel.
                    click("Color")
                    wait_for(
                        lambda: selected_group("Color"),
                        process,
                        "the Color group selected",
                    )
                    click("Light")
                    wait_for(
                        lambda: selected_group("Light"),
                        process,
                        "the Light group selected",
                    )

                    def enabled_exposure():
                        obj = named("Exposure", VALUE, 51)
                        if obj is None:
                            return None
                        if not is_enabled(node_states(dbus.Interface(obj, ACCESSIBLE))):
                            return None
                        return obj

                    slider = wait_for(
                        enabled_exposure,
                        process,
                        "the enabled Exposure slider",
                    )
                    properties = dbus.Interface(slider, PROPERTIES)
                    if float(properties.Get(VALUE, "CurrentValue")) != 0.0:
                        raise RuntimeError("Unexpected initial exposure")
                    properties.Set(
                        VALUE, "CurrentValue", dbus.Double(0.75, variant_level=1)
                    )
                    sidecar = photo.with_suffix(".xmp")
                    wait_for(
                        lambda: exposure_value(sidecar) == 0.75,
                        process,
                        "the Exposure sidecar autosave",
                    )
                    click("Undo")
                    wait_for(
                        lambda: exposure_value(sidecar) == 0.0,
                        process,
                        "the Undo sidecar autosave",
                    )
                    click("More tools")
                    click("Film")
                    click(FILM_LOOK[1])
                    wait_for(
                        lambda: film_look(sidecar) == FILM_LOOK[0],
                        process,
                        "the film look sidecar autosave",
                    )
                    if photo.read_bytes() != original_bytes:
                        raise RuntimeError("Original RAW was modified")
                    print(
                        "AT-SPI photo open, Exposure autosave, Undo autosave and film look pass."
                    )
                    print("Original RAW bytes unchanged; Wayland DISPLAY is unset.")
                except Exception:
                    log.seek(0)
                    print(log.read())
                    print(tree_dump())
                    raise
                finally:
                    if process.poll() is None:
                        process.terminate()
                        try:
                            process.wait(timeout=10)
                        except subprocess.TimeoutExpired:
                            process.kill()
                            process.wait()
    finally:
        try:
            if process is not None and process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
        finally:
            status.Set("org.a11y.Status", "IsEnabled", original_enabled)
            print(f"Desktop accessibility restored to {bool(original_enabled)}.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    inspect(parser.parse_args().binary.resolve(strict=True))


if __name__ == "__main__":
    main()
