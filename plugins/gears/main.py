"""The gears plugin: GEAR draws an involute spur gear from a form.

Read this file top to bottom: it is written as a template for your own plugin.

  1. `import loricad` is the SDK the app puts on the plugin's path.
  2. `@loricad.command(NAME, LABEL)` registers a command the user types (or
     clicks in the ribbon, see plugin.toml). The function gets a `cmd`.
  3. `cmd.form(...)` opens a popup window and waits for a button.
  4. `cmd.get_point(...)` asks for a point on the drawing.
  5. `cmd.add_*` collects what to draw. Nothing is in the drawing until the
     function returns, and then it all goes in as ONE undo step. Esc, or an
     exception, leaves the drawing untouched.
  6. `loricad.run()` hands control to the app. It must be the last line.

The gear maths lives in gear_math.py, which knows nothing about LoriCAD.
"""

import json
import math
import os

import loricad

from gear_math import MIN_TEETH, Gear, centre_distance, mating_rotation

PRESSURE_ANGLES = ["14.5", "20", "25"]

# What the form shows the first time, and what it falls back to.
DEFAULTS = {
    "module": 2.0,
    "teeth": 20,
    "angle": "20",
    "bore": 8.0,
    "pitch_circle": True,
    "mate_teeth": 0,
}


def settings_path():
    # data_dir() is the plugin's own writable folder. It survives updates and
    # reinstalls, unlike plugin_dir(), which is the read-only package.
    return os.path.join(loricad.data_dir(), "last.json")


def load_settings():
    try:
        with open(settings_path(), encoding="utf-8") as f:
            return {**DEFAULTS, **json.load(f)}
    except (OSError, ValueError):
        return dict(DEFAULTS)


def save_settings(values):
    try:
        with open(settings_path(), "w", encoding="utf-8") as f:
            json.dump(values, f)
    except OSError:
        pass  # remembering the values is a convenience, never a reason to fail


def ask(cmd):
    """Open the popup. Returns the values, or None when the user cancelled."""
    last = load_settings()
    button, values = cmd.form(
        "Spur gear",
        [
            loricad.heading("Gear"),
            loricad.number("module", "Module (mm per tooth)", last["module"], min=0.1, max=100),
            loricad.number("teeth", "Number of teeth", last["teeth"], min=MIN_TEETH, max=300),
            loricad.dropdown("angle", "Pressure angle (degrees)", PRESSURE_ANGLES, last["angle"]),
            loricad.number("bore", "Bore diameter (0 for none)", last["bore"], min=0),
            loricad.checkbox("pitch_circle", "Draw the pitch circle", last["pitch_circle"]),
            loricad.separator(),
            loricad.heading("Mating gear"),
            loricad.text("Teeth of a second gear drawn meshing with the first. 0 draws one gear."),
            loricad.number("mate_teeth", "Teeth of the mating gear", last["mate_teeth"], min=0, max=300),
        ],
        buttons=["Cancel", "Draw"],
    )
    # `button` is the label that was pressed, or None if the window was closed.
    if button != "Draw":
        return None
    save_settings(values)
    return values


def draw_gear(cmd, gear, centre, bore, pitch_circle, rotation):
    outline = gear.outline(rotation)
    cmd.add_polyline([(centre.x + x, centre.y + y) for x, y in outline], closed=True)
    if bore > 0:
        cmd.add_circle(centre, bore / 2)
    if pitch_circle:
        # Attributes (colour, layer id, linetype...) are keyword arguments.
        cmd.add_circle(centre, gear.pitch_radius, color={"mode": "rgb", "r": 128, "g": 128, "b": 128})


@loricad.command("GEAR", "Draw a spur gear")
def gear_command(cmd):
    values = ask(cmd)
    if values is None:
        return
    try:
        gear = Gear(values["module"], int(round(values["teeth"])), float(values["angle"]))
        mate_teeth = int(round(values["mate_teeth"]))
        mate = Gear(values["module"], mate_teeth, float(values["angle"])) if mate_teeth else None
    except ValueError as problem:
        # Say what is wrong and stop; nothing has been added yet.
        cmd.say(str(problem))
        return
    bore = values["bore"]
    if bore >= 2 * gear.root_radius - gear.module or (mate and bore >= 2 * mate.root_radius - mate.module):
        cmd.say("The bore leaves no wall inside the teeth: use a smaller bore.")
        return

    centre = cmd.get_point("Centre of the gear")
    draw_gear(cmd, gear, centre, bore, values["pitch_circle"], 0.0)
    if mate:
        # The mate sits on the +x side, tooth to space with the first gear.
        place = loricad.Point(centre.x + centre_distance(gear, mate), centre.y)
        draw_gear(cmd, mate, place, bore, values["pitch_circle"], mating_rotation(mate_teeth))

    cmd.say(
        f"Gear: {gear.teeth} teeth, module {gear.module:g}, pitch diameter {2 * gear.pitch_radius:g}, "
        f"outside diameter {2 * gear.tip_radius:g}."
    )
    if mate:
        cmd.say(f"Mating gear: {mate.teeth} teeth, centres {centre_distance(gear, mate):g} apart.")


# Hand over to the app: this serves the commands until the app stops the plugin.
loricad.run()
