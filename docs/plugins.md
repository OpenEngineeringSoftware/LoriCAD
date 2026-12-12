# Writing a LoriCAD plugin

A plugin is a Python program that LoriCAD starts when the user switches it on. It adds commands the
user can type or click, asks for points and values, and draws. It runs as its own process with no
sandbox, so a crash in a plugin cannot take the drawing down.

This page is the author's guide. How plugins are built into the app (the wire protocol, the runner,
limits) is in `docs/ARCHITECTURE.md`, "Plugins"; what is not built yet is in `docs/parking_lot.md`.

## Start from a working plugin

Two plugins ship with the program, in `plugins/` in the repository. Copy the folder, change `id` and
`name` in `plugin.toml`, and edit `main.py`.

| Plugin | Read it to learn |
|---|---|
| `plugins/gears/` | The smallest complete plugin: one command, a form, a point prompt, drawing with attributes, remembered settings, maths kept apart and tested. Start here. |
| `plugins/example/` | Everything else: panels, a floating window, status bar items, events, contextual and hidden ribbon tabs, aliases, shortcuts and right-click items. |

## The package

A plugin is a folder (or a zip of its contents renamed `.lcplugin`):

```
plugin.toml     the manifest (required)
main.py         the entry script named by `entry`
icon.png        optional, shown on the Plugins page
README.md       optional
any other files your code needs (more .py files, data, images)
```

Switch it on in **Settings > Plugins**. Install a package or a folder from the same page, or put the
folder in the `plugins/` folder of your profile. Installing never switches a plugin on.

`plugin.toml` holds the id, name, version, `api = 1`, the entry script and the permissions it asks
for (`write` to draw, `read` to read the drawing, `commands`, `files`). It also declares the ribbon
buttons, command-line aliases, shortcuts and right-click items, so they exist before the plugin
starts. Every field is commented in `plugins/gears/plugin.toml`.

Ribbon buttons go on a `tab`. A tab that is one of the usual tabs puts your panel on it; any other
name makes a tab shared by every plugin that names it alike. The built-in plugins use **Plugins**.

## What a command looks like

```python
import loricad

@loricad.command("HELLO", "Say hello")
def hello(cmd):
    p = cmd.get_point("Where?")      # waits for the user; Esc ends the command, nothing is drawn
    cmd.add_circle(p, 5)             # queued, not drawn yet
    cmd.say("Done.")                 # a line on the command line

loricad.run()                        # always the last line
```

- The function runs each time the user starts the command, and may wait as long as it likes.
- Everything added with `cmd.add_*` goes into the drawing as one undo step when the function returns.
  An exception, or Esc at a prompt, leaves the drawing as it was.
- Ask with `get_point`, `get_distance`, `get_angle` (radians), `get_number`, `get_string`,
  `get_keyword`, or several answers at once with `cmd.form`.
- Draw with `add_line`, `add_circle`, `add_polyline`, `add_rectangle`, or `add` for a ready-made entity.
  Extra keyword arguments (`color`, `layer_id`, `linetype`, `lineweight`) are the object's attributes.
- `loricad.data_dir()` is a folder you may write to, kept across updates. `loricad.plugin_dir()` is
  your own read-only package.

The SDK's docstrings (`sdk/python/loricad/__init__.py`) document every call.

## Worked example: the gears plugin

`GEAR` opens a form, asks for a centre and draws an involute spur gear, and optionally a second gear
meshing with it. Each file shows one habit worth copying.

**`gear_math.py`: keep the maths out of the plugin.** It imports nothing from LoriCAD and takes
plain numbers, so it is tested alone (`python -m unittest` in the folder) and reusable. Put your own
geometry in a module like this and keep `main.py` thin.

**`main.py`, step by step:**

1. `ask(cmd)` calls `cmd.form(...)` with a heading, number fields (with `min` and `max`), a dropdown,
   a checkbox and a separator. It returns `(button, values)`: the label of the button pressed, or
   `None` when the window was closed, and every control's value by id. Only "Draw" goes on.
2. The last values are saved as JSON in `loricad.data_dir()` and fed back into the form next time. A
   missing or damaged file falls back to defaults, and a failed save never fails the command.
3. The input is checked *before* the point is asked for, so the user is not made to click and then
   told it was wrong. A problem is reported with `cmd.say(...)` and `return`.
4. `cmd.get_point("Centre of the gear")` waits for a click or typed coordinates. Esc raises
   `loricad.Cancelled`, which the SDK handles, so the plugin has no cancel code.
5. `draw_gear` queues one closed polyline for the teeth, a circle for the bore and a grey circle for the
   pitch circle (a colour attribute). A mating gear is queued the same way, placed and phased so its
   teeth fall in the first gear's spaces. The whole pair is one undo step named "Draw a spur gear".
6. `cmd.say(...)` reports the sizes, and falling off the end of the function sends the drawing changes.

**`plugin.toml`:** one `[[ribbon]]` button on the shared **Plugins** tab, an `[[alias]]`
(`SPURGEAR`), and `[permissions] write = true`, because it draws and reads nothing.

**Limits of the gear itself:** the tooth is an involute sampled into straight segments with a plain
root arc, so there is no root fillet, profile shift or undercut correction, and it needs at least 8
teeth.

## Before you share it

- Run it with the plugin switched on and try the command, Esc at each prompt, and a bad value.
- Zip the folder's contents, rename the zip `.lcplugin`, and install it from the Plugins page.
- Plugins run as the user with no sandbox. List only the permissions you need.
