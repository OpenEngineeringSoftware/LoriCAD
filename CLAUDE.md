# CLAUDE.md

LoriCAD: a 2D-only CAD app in Rust on egui/eframe, with an AutoCAD-2020-style ribbon, dockable panels and a command line. Windows and Linux are both targets (Linux has been run only on Linux Mint, with the 0.1.0-beta.1 and 0.1.0 tarballs, on 24-10-2026). Licence GPL-3.0-or-later. Repo: https://github.com/OpenEngineeringSoftware/LoriCAD, branch `main`.

## Read first
- `docs/ARCHITECTURE.md`: the rules new code follows (crates, commands, Editor, files, geometry). Authoritative.
- `docs/ROADMAP.md`: the ordered plan (phases, sizes, exit tests) for trust, reach and depth, and "Next steps" for feature work; tick items and date them when done.
- `docs/plugins.md`: the plugin author's guide (a worked example is `plugins/gears/`); how plugins are built is "Plugins" in ARCHITECTURE.
- `docs/parking_lot.md`: everything known to be missing or left for later, by area (the to-do list).
- `docs/history.md`: the archived development diary (was `docs/ui_plan.md`, frozen 21-11-2026), for the reasoning behind older decisions. Never add to it.
- `2d_commands_reference.md`: the AutoCAD command list we work through as a roadmap.
- `Command_specifications.md` is the user's untracked scratch file: never stage it.
- `private_material/` is git-ignored (specs, PDFs, screenshots, scratch notes and the AutoCAD sample drawings): nothing in code or tests may depend on it, except the optional `bench_features` example, which skips files it cannot find. The sample drawings carry a work login in their headers, so they are never committed; tests use small hand-made data (or the ezdxf fixtures in `loricad-files/tests/fixtures/`) instead.

## Crates (dependencies point down)
`loricad-core` (document, entities, pure geometry) <- `loricad-commands` (registry, undo, Session, Editor, no egui) <- `loricad-files` (`.lcad` JSON, DXF) / `loricad-canvas` (camera, hit, snap, grips, paint) / `loricad-ui` (theme, widgets, ribbon, icons) <- `loricad-app` (binary `loricad`: AppState, command table, panels, `automation/` host). `loricad-api` (wire contract for outside callers, depends only on `loricad-core`) and `loricad-mcp` (binary `loricad-mcp`, the MCP server; depends on `loricad-api`, never on the app) and `loricad-agent` (the in-app assistant's loop; depends only on `loricad-api`; its loop knows no model vendor or drawing, and its one provider, `mistral/`, uses `ureq`) sit beside them; see docs/ARCHITECTURE.md "Automation and MCP" and `docs/mcp.md`.

## How a command is built
A command is `fn(&mut Editor) -> Result<(), Cancelled>` running on its own thread; it asks (`ask_point`, `get_point`, `ask_object`, `ask_selection`, `pickset_or_select`...) and edits through `ed.transaction("Name", |tx| ...)` (one undo step). Maths goes in `loricad-core` as pure, tested functions; the command only asks and records. To add one: geometry + tests in `loricad-core`, a file in `loricad-app/src`, an `editor_command!` line in the module's own `commands()` (`commands.rs` collects them; a few commands are registered in `commands.rs` itself), an alias in `cmdline.rs`, a ribbon item in `ribbon_def.rs` (Home tab: `ribbon_def/home.rs`, and take the id off its `NOT_BUILT` list if it is there), an icon codepoint in `loricad-ui/src/icons.rs` (then `python scripts/export_icons.py` adds its SVG to `assets/icons`; icons are drawn through `loricad_ui::icon_set`, never the icon font directly), a description in `docs/ARCHITECTURE.md`, and its line taken off `docs/parking_lot.md` if it was listed. Recent examples to copy: `join.rs`, `offset.rs`, `edges.rs`.

## Conventions
- Entities are referred to by `EntityId`, never list position. Arc entity is CCW radians. Polyline `bulges` is empty or one per point (`bulges[i]` shapes segment i to i+1); always use `loricad_core::bulge`, never assume straight segments.
- No `unwrap`, `todo!`, `dbg!`, prints in production code; `unsafe` forbidden (tests may unwrap).
- Files stay under about 400 production lines; `loricad-app/tests/file_sizes.rs` enforces 450 (its list of files allowed to stay over is empty now).
- Keep the family consistent: when you change lints, CI, licence lists or policy files, make the same change in the siblings and in `../OpenAppTemplate` (the scaffold new apps start from).
- `.lcad` has a development phase and a stable phase (see the module notes in `loricad-files/src/native.rs`). Now it is development: `CURRENT_VERSION` is 0 and schema changes (new entity kinds, renamed fields) are made in place with NO version bump and no conversion. Never raise `CURRENT_VERSION` as part of a feature; setting it to 1 is a deliberate release step the user takes when the format is declared stable. Only from then on: a new entity kind bumps it (unknown kinds are refused, never skipped), an optional field does not, and each older version gets a conversion.
- Use `text::plural` for counts in text that is not translated; a message a command says counts with `Wording::count` (or `text::objects`), see "Translations" in `docs/ARCHITECTURE.md`. Match the surrounding code's comment density and naming.

## Checks (CI runs these on Windows and Linux)
```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
Gate commits on the real exit codes (don't pipe cargo into grep and then commit).

## Working with the user (James)
- Commit as James <133605871+JamesHodgkins@users.noreply.github.com> with NO Co-Authored-By trailer and never list Claude as a contributor.
- `main` is protected by a ruleset (pull request required, no force-push, no deletion) and Claude is not a bypass actor: work on a feature branch, push it when asked, and open a PR; the `check` jobs must pass before it merges. Push only when asked; the user usually says yes after each finished feature. Stage with `git add -u` plus explicitly named new files, never `git add -A`; check `git status` first.
- Keep `docs/ARCHITECTURE.md` and `docs/parking_lot.md` (and `docs/ROADMAP.md`'s next steps) up to date in the same change as a feature: describe what was built, take built items off the parking lot, and add what the change leaves out and any check it could not make (its "Checks still owed"). The pull request description carries the story: why it was built that way, what was tried by hand, and measurements; a budget or limit that later code must respect goes in `docs/ARCHITECTURE.md`.
- Follow AutoCAD behaviour and wording for commands unless told otherwise. If a selection exists when a command starts, skip its first selection stage.
- Finish with a short report: what changed, what is not done, and what to take next. Do not start new feature work without confirmation.

## Tooling notes (Windows)
- Shell is Git Bash/PowerShell. Avoid two heredocs in one Bash call; for multi-line Python edit scripts use the Write tool. Files may be CRLF in the working tree (git normalises); edits via the Edit tool work.
- Lucide icon font: `crates/loricad-ui/assets/fonts/lucide.ttf`; find a glyph's codepoint with fontTools (`getBestCmap`).
- Testing in the real app: `cargo build -p loricad-app` (always rebuild first), then drive the exe with PowerShell (launch, keys, clicks, screenshots). A click on a selected object's grip starts a grip edit, so pick selection points away from grips.
- Unit tests drive commands with `AppState`: `start_command`, `settle_command`, `answer_object`, `answer_enter`, `select_all` (see `edges.rs` and `join.rs` tests).

## Known gaps
The full list, by area, is `docs/parking_lot.md`; check it before saying something is or is not built. The gaps that change how you work:
- DWG is import only (no export, no layouts); DXF writes R12, or R2000 for layouts, blocks, ellipses, splines, hatches and text. The DXF we write for dimensions, multileaders, tables, attributes and blocks has been checked with ezdxf, not opened in AutoCAD.
- Dimensions, multileaders (`MLEADER`), legacy `LEADER`, dynamic blocks beyond the parameter kinds in the parking lot, hatch gradients and associative arrays are baseline: the parking lot says what each lacks.
- Fillet/chamfer variables are per user, not saved in the drawing.
- Linux has been run only on Linux Mint; nothing has been seen on a real Wayland session (dialogs and panels never pop out as windows there: `session::pops_out`).
