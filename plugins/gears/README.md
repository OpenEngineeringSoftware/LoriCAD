# Gears plugin

Adds one command, `GEAR` (also `SPURGEAR`, and a button in the Gears panel of the shared **Plugins** ribbon tab).

It opens a popup form: module, number of teeth, pressure angle (14.5, 20 or 25
degrees), bore diameter, whether to draw the pitch circle, and an optional
second gear that meshes with the first. Press **Draw**, then click the centre.
The gear is one closed polyline (a true involute tooth form) plus the bore and
pitch circles, and the whole thing is one undo step.

Switch it on in **Settings > Plugins**. The values you used last are kept in the
plugin's data folder and come back the next time.

Limits: 8 teeth or more; the root is a plain arc (no fillet); no profile shift or
undercut, so very small tooth counts are not corrected.

## Using it as a template

| File | What to learn from it |
|---|---|
| `plugin.toml` | The manifest: id, ribbon button, alias, permissions. Every line is commented. |
| `main.py` | A command that opens a form (`cmd.form`), asks for a point (`cmd.get_point`), draws (`cmd.add_polyline`, `cmd.add_circle`, with attributes), reports (`cmd.say`) and remembers settings (`loricad.data_dir()`). |
| `gear_math.py` | Plain maths with no LoriCAD in it, so it can be tested alone. |
| `test_gear_math.py` | Its tests: `python -m unittest` in this folder. |

Try it: copy the folder, change `id` and `name` in `plugin.toml`, and edit `main.py`. To
share it, zip the folder's contents and rename the zip `.lcplugin`.

The full author's guide is `docs/plugins.md`.

## Where to go next

This plugin is deliberately small: one command and one form. It does not use everything a plugin can do.
`plugins/example/` shows more of it:

| To learn | Look at |
|---|---|
| Panels, floating windows and a dock tab of your own (`loricad.set_panel`) | `example/main.py`, `TALLY` |
| Status bar items (`loricad.set_status`) | `example/main.py`, `RAYS` |
| Events such as `selection.changed` (`@loricad.on`) | `ARCHITECTURE.md`, "Plugins", stage 6b |
| Ribbon buttons that follow the selection, hidden tabs | `example/plugin.toml` |
| Keyboard shortcuts and right-click menu items | `example/plugin.toml` (`[[shortcut]]`, `[[menu]]`) |
| Keeping data on drawing objects (`cmd.get_data`, `cmd.set_data`) | `sdk/python/loricad/__init__.py` |
| Pip dependencies | `ARCHITECTURE.md`, "Plugins", stage 4c |

The full description of the plugin system is in `docs/ARCHITECTURE.md`, section "Plugins". The SDK's own
docstrings (`sdk/python/loricad/__init__.py`) document every call a command can make.
