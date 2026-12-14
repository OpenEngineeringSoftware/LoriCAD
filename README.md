<div align="center">

<img src="./docs/branding/loricad_logo.svg#gh-light-mode-only" alt="LoriCAD" width="420">
<img src="./docs/branding/loricad_logo_reverse.svg#gh-dark-mode-only" alt="LoriCAD" width="420">

**A fast, free, open-source 2D CAD application written in Rust.**

[![CI](https://github.com/OpenEngineeringSoftware/LoriCAD/actions/workflows/ci.yml/badge.svg)](https://github.com/OpenEngineeringSoftware/LoriCAD/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white)
![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-blue)
![Status](https://img.shields.io/badge/status-early%20development-yellow)
[![License: GPL v3](https://img.shields.io/badge/license-GPL--3.0-blue)](#license)
[![Last commit](https://img.shields.io/github/last-commit/OpenEngineeringSoftware/LoriCAD)](https://github.com/OpenEngineeringSoftware/LoriCAD/commits/main)
[![Issues](https://img.shields.io/github/issues/OpenEngineeringSoftware/LoriCAD)](https://github.com/OpenEngineeringSoftware/LoriCAD/issues)

<p>
<a href="#-try-it-in-30-seconds">Try it</a> ·
<a href="#-why-loricad">Why</a> ·
<a href="#-what-it-can-do">Features</a> ·
<a href="#-getting-started">Install</a> ·
<a href="#-roadmap">Roadmap</a> ·
<a href="#-contributing">Contribute</a>
</p>

</div>

<p align="center">
  <b>Built for people who think in command lines.</b><br>
  Type <code>L</code>, press Enter, click two points. A familiar ribbon, a real command line and short aliases, in one small native executable.
</p>

<p align="center"><img src="./docs/loricad-showcase.gif" alt="LoriCAD: a drawing with the ribbon, Properties panel, command line and Layers panel" width="850"></p>

## ⚡ Try it in 30 seconds

```text
Command: L                              ← Enter, or just press the space bar
Specify first point: 0,0
Specify next point or [Undo]: @100<30   ← typed polar coordinates
Specify next point or [Undo]: <click>   ← or pick with the mouse
Command: O                              ← Offset it
Specify offset distance: 5
Command: TR                             ← Trim, Fillet (F), Chamfer (CHA) ...
```

If that looks familiar, you are home.

## 🎯 Why LoriCAD?

- **Familiar.** A ribbon interface, a command line with the standard drafting command names and short aliases, and step-by-step prompts with options (`Specify first point:`, `[Undo/Close]`). If you have drafted in other CAD packages, your muscle memory carries over.
- **Fast and light.** Written in Rust on [egui](https://github.com/emilk/egui). One native executable, no interpreter, no runtime to install.
- **Opens your drawings.** Reads DXF and DWG (AutoCAD R14 through 2018 and later), writes DXF, and has its own `.lcad` format (still in development).
- **Robust.** Every change is one undo step, saves are atomic, autosave and crash recovery are built in, and a crash inside a command cannot take down your drawing.
- **Scriptable.** Write your own commands as [Python plugins](./docs/plugins.md), or let an assistant inspect and draw in your open drawings through an optional, off-by-default [MCP server](./docs/mcp.md), with every change undoable.
- **Your language.** The interface is available in English, German, French, Italian and Turkish.
- **Free for good.** GPL-3.0-or-later, no subscription, no telemetry.

> **Status:** LoriCAD is in early development. It already covers a large part of everyday 2D drafting, but features, commands and the `.lcad` format may still change. See the [roadmap](#roadmap) for what is missing.

> **Your drawings:** the native `.lcad` format is still in development (format version 0) and changes between releases without a conversion, so a drawing saved by one version may not open in a later one; the error then says which version saved it. To keep a drawing safe, also save a DXF copy (File > Save As, DXF), which any version and other CAD programs can read.

## 🧰 What it can do

**✏️ Drawing**
- Line, Construction line, Ray, Circle (centre/radius/diameter, 2P, 3P, TTR, TTT), Arc, Ellipse, Rectangle, Polygon, Donut, Point, Polyline (with arc segments), Spline (fit points or control vertices), Boundary and Hatch (patterns, solid, boundary detection and Edit Hatch)
- Divide and Measure, and Distance and Area to measure what you have drawn
- Typed or clicked input for points, distances and angles, with dynamic input and a live preview while you draw

**🔧 Modify**
- Move, Copy, Rotate, Mirror, Scale, Stretch, Trim, Extend, Lengthen, Offset, Fillet, Chamfer, Join, Break, Explode, Erase, Overkill, rectangular, polar and path Arrays, and Match Properties
- Cut, copy and paste (with base point, as block, to original coordinates), also between drawings
- Window, crossing, fence and lasso selection, Power Select (`QSELECT`), groups, grips to stretch, move, rotate, scale, mirror or copy, and a Properties panel for editing entity attributes
- Spline editing (trim, extend, break, join, offset, fillet), associative arrays with `ARRAYEDIT`, Align, and Find and Replace (`FIND`, Ctrl+F) for text, including inside block definitions
- Spline editing (trim, extend, break, join, offset, fillet), associative arrays with `ARRAYEDIT`, Align, and Find and Replace (`FIND`, Ctrl+F) for text, including inside block definitions

**🔤 Annotation**
- Single-line and multiline text, typed and edited in place, with text styles (including the LC Roman stroke font), fields that fill in from the drawing's properties, and spell checking (`SPELL`, with squiggles while you type)
- Dimensions (linear, aligned, angular, radius, diameter, arc length, ordinate) with dimension styles, Multileaders and Leaders with their styles, and Tables with table styles

**🧱 Blocks, references and layouts**
- Create and Insert blocks, block attributes, a Block Editor (`BEDIT`) with dynamic blocks (linear, rotation, flip, polar, XY, point, visibility and lookup parameters), Purge
- A Content Manager and Blocks palette: a personal library of blocks, linetypes, hatch patterns and styles that you can reuse across drawings
- External references (xrefs) with clipping, Bind and a palette, and raster images with clipping, adjustment and tracing to vectors
- Paper-space layouts with viewports (including non-rectangular clips), and plotting to PDF, SVG or a printer with a preview

**🎯 Canvas and interaction**
- Zoom and pan, grid, ortho and polar tracking, and the full set of object snaps (endpoint, midpoint, centre, intersection, perpendicular, tangent, nearest, parallel, extension and more) with object snap tracking
- Transparent commands: zoom, pan and toggles work while another command is running
- Right-click context menu, undo and redo for every document change, grouped per command

**🖥️ Interface**
- Ribbon interface, quick access toolbar, document tabs and status bar
- Dockable panels (layers, properties, command line) with a saved layout and remembered window state, and panels and dialogs that can pop out as their own windows (for a second monitor)
- Command line with familiar aliases (`L`, `C`, `PL`, `TR`, ...) and system variables via `SETVAR`. Type `ALIASES` to search, add, edit, disable or restore command aliases. Save applies them immediately and keeps them in your LoriCAD profile.
- Layers (on/off, freeze, lock, colour, linetype, lineweight) with layer tools such as `LAYFRZ`, `LAYISO` and `LAYMCUR`, saved layer states, a linetype manager, and current colour, linetype and lineweight
- Python [plugins](./docs/plugins.md) that add commands, ribbon buttons, panels and forms (a bundled example and a gear generator show how)
- A Lucide-based icon library exported as SVG, and dark and light themes

**💾 Files**
- Native `.lcad` format (JSON, in development: it may change between releases without a conversion; unknown content is refused rather than silently dropped, loading is size-limited)
- DXF import and export (R12, or R2000 for layouts, ellipses, splines, hatches and text)
- DWG import (AutoCAD R14, 2000, 2004, 2007 and 2010 or later) through the standalone `loricad-dwg` reader; there is no DWG export yet. 3D objects are shown as seen from above
- `.lcblock` files for single blocks, and the `.lcplugin` package for plugins
- Atomic saves, background open/save/export with a Cancel button, autosave and crash recovery, and a recent files list

## 🚀 Getting started

Download the latest build from the [Releases page](https://github.com/OpenEngineeringSoftware/LoriCAD/releases). A release marked **Pre-release** is a beta.

| System | File |
|---|---|
| Windows 10 or 11 (64-bit) | `LoriCAD-<version>-windows-x64.msi` (installer, from 0.1.1) or `LoriCAD-<version>-windows.zip` (portable) |
| Linux (64-bit Intel/AMD) | `LoriCAD-<version>-linux-amd64.deb` (Debian, Ubuntu, Mint; from 0.1.2), `LoriCAD-<version>-linux-x86_64.AppImage` (any distribution; from 0.1.2) or `LoriCAD-<version>-linux.tar.gz` |
| Linux (64-bit ARM, e.g. Raspberry Pi 4/5) | `LoriCAD-<version>-linux-arm64.deb` (Raspberry Pi OS, Debian, Ubuntu) or `LoriCAD-<version>-linux-aarch64.AppImage` (any distribution; experimental) or `LoriCAD-<version>-linux-aarch64.tar.gz` (community-tested) |

Each release also has a `SHA256SUMS` file to check your download against.

### Windows

**Installer** (releases from 0.1.1): run the `.msi`. It installs for your user only, so it needs no administrator rights, adds LoriCAD to the Start menu and makes `.lcad` files open in LoriCAD. Installing a newer version upgrades in place, and you remove it under Settings > Apps.

**Portable zip:**

1. Extract the zip to a folder of your choice. There is nothing to install.
2. Run `loricad.exe`. The folder also holds `loricad-mcp.exe` (for [AI assistants](#-ai-assistants-experimental)); keep the two together.
3. **Windows may warn about an unknown publisher.** LoriCAD is not code-signed yet, so SmartScreen can show "Windows protected your PC". If you trust the download (see "Check your download" below), choose **More info**, then **Run anyway**.
4. Only the older 0.1.0-beta.1 download needs the Microsoft [Visual C++ Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe); later releases carry what they need. If Windows says `VCRUNTIME140.dll` is missing, you have that beta: use a newer release.

### Linux

**Debian, Ubuntu and Linux Mint** (releases from 0.1.2): install the `.deb`, which adds LoriCAD to the applications menu and makes `.lcad` files open in it:

```bash
sudo apt install ./LoriCAD-<version>-linux-amd64.deb
```

Remove it with `sudo apt remove loricad`. **Any other distribution:** download the `.AppImage`, make it executable (`chmod +x LoriCAD-*.AppImage`) and run it. An AppImage unpacks itself to a different temporary folder each time, so use the `.deb` or the tarball if you want to set up an [AI assistant](#-ai-assistants-experimental), which needs a fixed path to `loricad-mcp`.

**Tarball:** extract and run.

```bash
tar -xzf LoriCAD-<version>-linux.tar.gz
cd LoriCAD-<version>-linux
./loricad
```

**Arch and Flatpak:** the build files are in `installer/linux/` (`arch/PKGBUILD` and `flatpak/`); they are built and checked in CI but not published to the AUR or Flathub yet.

**How well is Linux tested?** Every change is built on Ubuntu 22.04 and that same program is run in CI, under a virtual display, on Ubuntu 22.04 and 24.04, Debian 12, Fedora, Arch and openSUSE Tumbleweed: on X11 it opens a drawing, draws a line with the keyboard and mouse, undoes it, answers the assistant connection and quits; on Wayland (three of them) it starts, draws and closes. That uses software rendering and no real desktop environment, so real graphics cards, GNOME and KDE are not covered, and Wayland keyboard and mouse input is not exercised. Reports from real machines are welcome. [docs/linux.md](./docs/linux.md) has what it needs (a missing library is the usual reason it will not start), what is and is not tested, and fixes for common problems such as no file dialog or a blurry or oversized window.

### Check your download

Compare the file's SHA-256 with the one in `SHA256SUMS`:

```powershell
Get-FileHash .\LoriCAD-<version>-windows.zip -Algorithm SHA256   # Windows
```

```bash
sha256sum -c SHA256SUMS --ignore-missing                          # Linux
```

### Coming from OpenDraft

LoriCAD is the new name of OpenDraft (other projects already used that name). It is a clean rename, not an upgrade, so:

- Install LoriCAD beside OpenDraft, then uninstall OpenDraft once you have moved over; the two do not share files or settings.
- LoriCAD does not open `.odraft` files and does not read OpenDraft's settings. Open each old drawing in OpenDraft first and save it as DXF, then open the DXF in LoriCAD (DXF carries ordinary geometry, layers and blocks across; check dynamic blocks, fields, hatch associations and dimensions after opening, as those are not all kept).
- LoriCAD's own drawings are `.lcad` files. The assistant connection is now `loricad-mcp` (it was `opendraft-mcp`), so change the command in your assistant's configuration.

### First steps

Start a drawing with `L` (Line), `C` (Circle), `REC` (Rectangle) or `PL` (Polyline), then modify it with `M` (Move), `TR` (Trim), `O` (Offset) or `F` (Fillet). Press `F8` for ortho and `F3` for object snaps.

Prefer to build it yourself? See [Build from source](#build-from-source).

## 🤖 AI assistants (experimental)

LoriCAD can let an AI assistant that speaks the [Model Context Protocol](https://modelcontextprotocol.io) read your open drawings, measure them, draw in them and help with files. It is off by default and read-only until you allow more, every change is one Undo step, and files stay inside folders you approve. The download includes the `loricad-mcp` program next to `loricad` (or [build it from source](#build-from-source)); turn it on in Settings > Automation and see [docs/mcp.md](./docs/mcp.md) for setup, what it can do and troubleshooting.

## 🔒 Privacy

LoriCAD makes no network requests unless you allow it. The one thing it can do is check for new versions: on the Home page, or in Settings > Updates, you choose whether it may ask GitHub once a day which versions have been released. The request carries LoriCAD's version number and, as any web request does, your internet address; no drawings or personal details are sent. Nothing is downloaded or installed: a newer version is announced and its release page opens only when you click. Choose "Don't check" (or untick the setting) and it never contacts GitHub on its own. The AI assistant feature (above) is local and separate.

## 🛠️ Development

### Build from source

You need a recent stable [Rust toolchain](https://rustup.rs/).

```bash
git clone https://github.com/OpenEngineeringSoftware/LoriCAD.git
cd LoriCAD
cargo run --release -p loricad-app
```

The binary is called `loricad`. To build the AI assistant program too: `cargo build --release -p loricad-app -p loricad-mcp` (both end up in `target/release`).

On Linux you also need the windowing development libraries first (Debian/Ubuntu):

```bash
sudo apt-get install -y libxkbcommon-dev libwayland-dev libx11-dev libxcb1-dev libgl1-mesa-dev
```

A debug build keeps its settings apart from an installed release (see [CONTRIBUTING.md](./CONTRIBUTING.md)).

### Checks

CI runs formatting, clippy and the tests on Windows and Linux. To run the same checks locally:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Warnings are errors in CI (`RUSTFLAGS=-D warnings`). `unsafe` is forbidden, and `unwrap`, `todo!`, `dbg!` and prints are linted in production code.

### Project layout

| Crate | Purpose |
|---|---|
| `loricad-core` | Document, entities and geometry |
| `loricad-commands` | Command registry, undo history, sessions and the `Editor` used by commands |
| `loricad-files` | File formats: native `.lcad`, DXF, DWG import, atomic save |
| `loricad-dwg` | A standalone DWG reader (no dependencies on the rest of the workspace) |
| `loricad-raster` | Safe decoding and processing of raster images |
| `loricad-content` | The Content Manager's library, `.lcblock` and `.lcpack` files |
| `loricad-agent` | The harness for the in-app assistant (provider-neutral loop; no model vendor or drawing knowledge) |
| `loricad-canvas` | Camera, drawing view, hit-testing, snapping, selection |
| `loricad-ui` | Theme, widgets, ribbon, icons, shortcuts |
| `loricad-api` | The wire contract for AI assistants and other outside callers (ids, messages, limits, the file-path gate) |
| `loricad-mcp` | `loricad-mcp`, the MCP server program that talks to the running app |
| `loricad-app` | The application: state, command table, panels, dock, the automation host |

Dependencies point downward: the document knows nothing about the UI. Read [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) for how it works and the rules new code follows, and [docs/parking_lot.md](./docs/parking_lot.md) for what is not built yet.

## 📍 Roadmap

Work follows the standard 2D drafting command set; [`docs/parking_lot.md`](./docs/parking_lot.md) lists everything not built yet. [`docs/ROADMAP.md`](./docs/ROADMAP.md) is the plan for what comes first and why: Linux as a first-class platform, trust in files, what makers need, and community.

Recently built: Python plugins, tables, external references, raster images, spell check, Find and Replace, the Content Manager, saved layer states, spline editing, and DWG import back to R14.

- **Trust in files:** fuzzing the DXF, DWG and `.lcad` readers (started), golden-image rendering tests, and checking our DXF in other CAD programs, AutoCAD included
- **Linux:** real-hardware and desktop-environment testing (CI covers six distributions on a virtual display); publishing to Flathub and the AUR
- **Makers:** checking plots and SVG against laser-cutter software and a printed ruler, layers as cut settings, templates and a first-hour tutorial
- **Declaring `.lcad` stable**, so that a saved drawing opens in every later release
- **Commands still dimmed in the ribbon:** Gradient, Blend, Volume, QuickCalc, Edit Attributes and Collect for multileaders
- **Depth:** the rest of dimensions (DWG import, colours and linetypes in styles, more arrowheads), a single object for associative arrays, more dynamic block parameters, multiline attributes, `.lin` and `.pat` files, hatch gradients
- **Plugins:** more panel controls, windows and ribbon layout that plugins and users can extend
- **Other:** DWG export, Windows code signing

## 🤝 Contributing

Contributions are welcome, from bug reports to whole commands. Every command is a small function that asks for input and records one undo step, so adding one is a good first project: [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) walks through it, and [docs/parking_lot.md](./docs/parking_lot.md) lists what is not built yet. Please read the [contribution guidelines](./CONTRIBUTING.md) and our [Code of Conduct](./CODE_OF_CONDUCT.md), and open an issue to discuss larger changes first. Changes must pass `cargo fmt`, `cargo clippy` and `cargo test`.

## 💬 Feedback and support

Use the [issue tracker](https://github.com/OpenEngineeringSoftware/LoriCAD/issues) for bug reports and feature requests (there are forms for both). For a question or an idea, use [Discussions](https://github.com/OpenEngineeringSoftware/LoriCAD/discussions), or email the address below. For a security problem, do not open an issue: see the [security policy](./SECURITY.md).

Email: contact@openengineering.uk

## 📜 License

LoriCAD is licensed under the GNU General Public License v3.0 (GPL-3.0). The full text is in the [LICENSE](./LICENSE) file. Each download also contains `THIRD-PARTY-LICENSES.txt`, the notices for the libraries, fonts and icons LoriCAD includes.

## 🙏 Acknowledgments

⭐ If LoriCAD is useful or interesting to you, a star on GitHub helps others find it.

AutoCAD, DWG and DXF are trademarks or registered trademarks of Autodesk, Inc. LoriCAD is an independent project and is not affiliated with, endorsed by or sponsored by Autodesk. Names are used only to describe file and command compatibility.

Thanks to the creators and contributors of the open-source CAD projects that inspired this one, and to the [egui](https://github.com/emilk/egui) community.
