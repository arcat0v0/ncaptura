# NCaptura CLI Quick Guide

[中文](../README.md) | English

NCaptura is a GTK4 + Libadwaita screenshot / screen-recording / OCR / translation tool. Besides the graphical UI, every capability is also available through the CLI.

This document focuses on CLI usage, so you can bind hotkeys or call it from scripts directly.

System integration lives in compile-target-selected backends under `src/platform/`; only Linux/Wayland is implemented. The `linux/` backend owns screenshots, recording, clipboard access, process signals, niri window information, and Python paths. Feature orchestration remains in core modules such as `src/capture/`, while the GTK frontend lives in `src/ui/` with shared overlay configuration in `src/ui/overlay.rs`. This separation does not add Windows/macOS support. Region selection supports negative coordinates and reports malformed geometry explicitly.

## Features

- **Screenshot**: interactive region / fullscreen (focused output), saved to your pictures directory
- **Screen recording**: region / window / fullscreen, optional system audio, with a top-right HUD to pause or stop anytime; window recording uses the Wayland ScreenCast portal and does not fall back to a fixed rectangle
- **Screenshot OCR**: select a screen region and recognize Chinese/English text with PaddleOCR (Paddle inference models, downloaded automatically on first recognition)
- **Selection translation**: select text with the mouse, press the hotkey, and get it translated
- **Input translation**: hotkey opens a translation window; type the text and press Enter
- **Screenshot translation**: select a screen region to recognize its text and translate it into the target language
- **Result popups**: Libadwaita-style floating windows carrying OCR / translation results, with in-place editing, line-break removal, copy-to-clipboard, and target-language switching; the layout adapts to the orientation of the screen the window lands on

## 1. Requirements

A Wayland session is recommended. Runtime dependencies (Arch package names):

- `grim`: screenshots
- `slurp`: region selection (required for the `region` target)
- `wf-recorder`: screen recording
- `gstreamer`, PipeWire GStreamer and H.264/Vorbis encoder plugins: window recording
- `wl-clipboard`: clipboard read/write (copying results, reading the primary selection)
- `libpulse`: optional, only used for automatic audio device selection with `--audio` (pactl)

Multi-desktop support is detected automatically via `XDG_CURRENT_DESKTOP`:

| Feature | niri / wlroots | KDE | GNOME |
| --- | --- | --- | --- |
| Region screenshot | slurp + grim | spectacle | xdg-desktop-portal |
| Fullscreen screenshot | grim | spectacle | xdg-desktop-portal |
| Window screenshot | window picker + grim | spectacle (active window) | xdg-desktop-portal |
| Region recording | wf-recorder | not supported yet | not supported yet |
| Fullscreen recording | wf-recorder | portal + PipeWire | portal + PipeWire |
| Window recording | portal + PipeWire | same | same |

KDE screenshots need `spectacle` (bundled with Plasma; `grim`/`slurp` are not needed there).
GNOME screenshots rely on the session's `xdg-desktop-portal`; region / window selection is
handled by the GNOME Shell screenshot UI. Fullscreen and window recording are available across
all desktops; region recording is limited to wlr-protocol compositors (`wf-recorder`) due to
portal protocol constraints.

OCR additionally requires a system Python 3.10–3.13 (see section 3).

## 2. Installation

### Prebuilt packages (recommended)

Download the matching format from the [Releases](https://github.com/arcat0v0/ncaptura/releases) page:

- **deb**: `sudo dpkg -i ncaptura_*.deb`
- **rpm**: `sudo dnf install ncaptura-*.rpm`
- **tar.gz**: portable binary archive (no desktop entry or system integration); extract and put `ncaptura` on your `PATH`

Prebuilt packages are built on Debian 13 and require glibc 2.41 or newer, plus the GTK4, Libadwaita, and gtk4-layer-shell runtime libraries. Ubuntu 24.04 does not meet these requirements; build from source and install gtk4-layer-shell separately.

Note: prebuilt packages do not bundle system tools like `grim`/`slurp`/`wf-recorder`/`wl-clipboard`; install them with your distribution's package manager.

### Via PKGBUILD (Arch Linux)

The development package script lives at [`aur/ncaptura-git/PKGBUILD`](../aur/ncaptura-git/PKGBUILD) and tracks the main branch. Download only the packaging script; cloning the entire project first is unnecessary:

```bash
mkdir ncaptura-build
cd ncaptura-build
curl -fLO https://raw.githubusercontent.com/arcat0v0/ncaptura/main/aur/ncaptura-git/PKGBUILD
less PKGBUILD
makepkg -si
```

Review the script before running `makepkg -si`. makepkg fetches the upstream source, installs dependencies, builds, and installs the package; subsequent builds reuse and update the source cache. Remove the package with `sudo pacman -R ncaptura-git`.

### From source

```bash
git clone https://github.com/arcat0v0/ncaptura.git
cd ncaptura
cargo +stable install --path . --root ~/.local
```

Make sure `~/.local/bin` is in your `PATH`, then verify with `ncaptura help`.

### Local development and testing

From the project root, use Cargo to build the current working tree, including uncommitted changes, without installing or replacing the system version:

```bash
cargo +stable run -- help
cargo +stable run -- screenshot region
cargo +stable test
```

To test a release build:

```bash
cargo +stable build --release
./target/release/ncaptura help
```

Use `+stable` explicitly: the default nightly toolchain on the development machine does not include Cargo. The packaging script builds remote source, not uncommitted local changes. Local runs still use the current user's configuration and application data; screenshots, recording, and popup windows require a real Wayland session.

## 3. OCR Setup

OCR recognition is built on PaddleOCR and its Paddle inference models (the PP-OCR series). On first use, NCaptura **automatically initializes** the OCR environment and displays a progress bar in the window; you can also pre-initialize manually from the terminal (creates an isolated Python virtual environment at `~/.local/share/ncaptura/ocr-venv`, leaving your system Python untouched):

```bash
ncaptura ocr setup
```

- **`uv` recommended** (e.g. Arch: `sudo pacman -S uv`): when `uv` is available, NCaptura automatically provisions a standalone Python 3.12 runtime under `~/.local/share/ncaptura/python` and installs dependencies faster without being blocked by system Python 3.14
- **Backward compatible**: falls back to system/PATH Python 3.10–3.13 if `uv` is not installed (PaddlePaddle does not publish prebuilt wheels for Python 3.14 yet)
- paddlepaddle is pinned to 3.2.x: 3.3.0/3.3.1 crash on CPU inference inside oneDNN PIR (`ConvertPirAttribute2RuntimeAttribute not support`)

**Models are downloaded separately**: the first OCR run automatically downloads inference models (roughly a hundred MB) from the PaddleX model server (`paddle-model-ecology.bj.bcebos.com`) into `~/.local/share/ncaptura/models`; keep the network available for that first run — recognition is fully offline afterwards.

## 4. CLI Reference

### Screenshots

```bash
ncaptura screenshot region
ncaptura screenshot fullscreen
ncaptura screenshot window
```

- `region`: interactive region selection via `slurp`
- `fullscreen`: full-screen capture (prefers the focused output under niri)
- `window`: window screenshot (use the GUI picker under niri; active window on KDE; desktop UI selection on GNOME)

### Recording

```bash
ncaptura record start region
ncaptura record start fullscreen
ncaptura record start window
ncaptura record start region --audio
ncaptura record start fullscreen --audio
ncaptura record start window --audio
ncaptura record stop
```

- `record start ...`: starts a background recording with a top-right HUD (pause/stop)
- `--audio`: records audio
- `record stop`: stops the recording started via the CLI

### OCR & Translation

```bash
ncaptura ocr
ncaptura ocr <image-path>
ncaptura ocr -
ncaptura ocr setup
ncaptura translate region
ncaptura translate selection
ncaptura translate input
```

- `ocr`: select a region, recognize text with PaddleOCR, and open the result window
- `ocr <image-path>`: recognize an existing image file, so any other screenshot tool works
- `ocr -`: read image data from stdin, e.g. `grim -g "$(slurp)" - | ncaptura ocr -`
- `ocr setup`: initialize / rebuild the OCR Python environment (see section 3)
- `translate region`: select a region, recognize its text, and translate
- `translate selection`: translate the mouse-selected text (primary selection)
- `translate input`: open the input-translation window; type and press Enter

Result windows support in-place editing, line-break removal ("整理段落"), and copying to the clipboard (content survives window close).
The OCR window can send the current text to translation in one click; the translation window lets you pick the target language from the header and re-translates instantly.
Popups float as overlay layers (see section 8); close them with `Esc` or the header button.
Window size adapts to the current screen: image-left/text-right on landscape displays, image-top/text-bottom on portrait ones.

Translation uses Bing Translator by default (no API key required); Chinese content auto-translates to English, other languages to Chinese.
To use [mozhi](https://codeberg.org/aryak/mozhi) (public or self-hosted instances) instead, switch `translate.backend` in the config file (see section 5).

### Help

```bash
ncaptura version
ncaptura help
```

## 5. Configuration File

Optional config file: `~/.config/ncaptura/config.yaml` (defaults apply when absent). Example (every item shows its default behavior; uncomment to change):

```yaml
# Output root directory (screenshots, recordings); ~ expansion supported
# Default: pictures directory/NCaptura (usually ~/Pictures/NCaptura)
# output_dir: ~/Pictures/NCaptura

ocr:
  # Python interpreter of the PaddleOCR environment
  # Default: ~/.local/share/ncaptura/ocr-venv/bin/python
  # Overridable via the NCAPTURA_OCR_PYTHON environment variable
  # python: /path/to/python

  # Model cache directory
  # Default: ~/.local/share/ncaptura/models
  # model_dir: ~/.local/share/ncaptura/models

translate:
  # Translation backend: bing (default, no key required) / mozhi
  # backend: bing

  # Bing translator entry URL (only for backend: bing; redirects to the nearest endpoint by default)
  # bing_url: https://www.bing.com/translator

  # mozhi instance URL (only for backend: mozhi); defaults to automatic failover across public instances
  # Self-hosted example (mozhi-git on Arch, default port 3000):
  # mozhi_url: http://127.0.0.1:3000

  # mozhi engine (only for backend: mozhi): google / duckduckgo / deepl / reverso / yandex / mymemory
  # engine: google

  # Fixed target language; default auto-detects by content (Chinese→English, others→Chinese)
  # target: zh-CN
```

If the config file fails to parse, a warning is printed and defaults are used — nothing breaks.

## 6. Output Locations

Saved under `pictures directory/NCaptura` by default (changeable via `output_dir`):

- Screenshots: `~/Pictures/NCaptura/screenshots/`
- Recordings: `~/Pictures/NCaptura/recordings/`

File name examples:

- `screenshot-region-20260224-213015.png`
- `recording-fullscreen-20260224-213102.mkv`

Application data follows the XDG directory specification:

| Content | Location |
| --- | --- |
| Config file | `~/.config/ncaptura/config.yaml` |
| OCR Python environment | `~/.local/share/ncaptura/ocr-venv/` |
| OCR models | `~/.local/share/ncaptura/models/` |
| OCR helper script (auto-rebuilt if deleted) | `~/.cache/ncaptura/` |
| Recording state file | `~/.local/state/ncaptura/recording.json` |

## 7. Recording State File (CLI)

A recording started via the CLI writes a state file used by a later `record stop`:

- `~/.local/state/ncaptura/recording.json`

If `XDG_STATE_HOME` is set, the corresponding state directory is used instead.

## 8. niri Hotkey Examples

Bind directly in your niri config:

```kdl
Mod+Shift+S    { spawn "ncaptura" "screenshot" "region"; }
Mod+Shift+F    { spawn "ncaptura" "screenshot" "fullscreen"; }
Mod+Shift+R    { spawn "ncaptura" "record" "start" "region"; }
Mod+Shift+A    { spawn "ncaptura" "record" "start" "region" "--audio"; }
Mod+Shift+E    { spawn "ncaptura" "record" "stop"; }
Mod+Shift+O    { spawn "ncaptura" "ocr"; }
Mod+Shift+T    { spawn "ncaptura" "translate" "region"; }
Mod+Shift+Y    { spawn "ncaptura" "translate" "selection"; }
Mod+Shift+I    { spawn "ncaptura" "translate" "input"; }
```

OCR / translation popups float above the screen as wlr-layer-shell overlay layers (the same mechanism as the recording HUD);
on compositors supporting the protocol, such as niri, they are never tiled and need no window rules;
on desktops without layer-shell they fall back to regular windows.

## 9. FAQ

### `record stop` complains about an unreadable state file

Usually means no CLI-started recording exists, or the state file was cleaned up. Run `record start ...` before stopping.

### A command is reported missing (e.g. `grim`/`wf-recorder`)

Install the dependencies and make sure the commands are in your `PATH`.

### Screenshot on KDE Wayland fails with compositor doesn't support the screen capture protocol

The wlr-screencopy protocol `grim` relies on is not available on KWin. On KDE sessions this
tool uses its spectacle backend instead (auto-detected; `spectacle` must be installed). This
error message usually comes from an older version.


### Screenshots or selection translation misbehave on GNOME

Screenshots go through xdg-desktop-portal; region / window selection is handled by the GNOME
Shell screenshot UI. Since GNOME 48 there is an upstream regression where interactive
screenshots may fail — fall back to fullscreen capture if that happens. Selection
translation may not work on GNOME (Mutter does not implement the wlr data-control protocol
that wl-clipboard relies on).

### `region` selection does not work

Make sure `slurp` is installed and your session supports interactive region selection.

### OCR reports "OCR Python environment not found"

Run `ncaptura ocr setup`; a system Python 3.10–3.13 is required.
The first recognition downloads models, so a long wait is normal.

### Translation fails or times out

If Bing Translator is temporarily rate-limited or unreachable, retry later, set `translate.bing_url` in `config.yaml`, or switch `translate.backend` to `mozhi` (optionally pointing `translate.mozhi_url` at a self-hosted instance).
