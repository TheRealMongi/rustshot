# RustShot

A local screenshot tool for Linux, macOS, and Windows. Open it, choose a full-screen, region, or window capture, review the image, then save or copy a PNG. Nothing is uploaded.

---

## Table of contents

- [Get the app](#get-the-app)
  - [Linux](#linux)
  - [macOS](#macos)
  - [Windows](#windows)
- [Build from source](#build-from-source)
  - [Prerequisites](#prerequisites)
  - [Linux build](#linux-build)
  - [macOS build](#macos-build)
  - [Windows build](#windows-build)
- [How to take a screenshot](#how-to-take-a-screenshot)
- [Troubleshooting capture failures](#troubleshooting-capture-failures)
- [Help inside the app](#help-inside-the-app)

---

## Get the app

### Linux

#### Option A — Debian / Ubuntu package (recommended)

Download the latest `.deb` from the [Releases](../../releases) page, then install it:

```sh
sudo apt install ./rustshot_0.1.0_amd64.deb
```

The package installs the binary to `/usr/bin/rustshot`, adds an application-menu entry, registers a 256 × 256 icon, and places license and README files in `/usr/share/doc/rustshot/`. On KDE Plasma, PrintScreen launches RustShot automatically once the desktop file is in place.

#### Option B — Build and install from source

```sh
git clone https://github.com/TheRealMongi/rustshot.git
cd rustshot
./install.sh
```

`install.sh` builds a release binary (if `target/release/rustshot` does not already exist) and installs it to `~/.local/bin/rustshot` together with a desktop entry and a 256 × 256 icon (set `PREFIX` to change the base directory). Make sure `~/.local/bin` is on your `PATH` (it usually is on modern distros).

After installation, open RustShot from the application menu or run `rustshot` in a terminal.

**KDE Plasma shortcut:** if the PrintScreen key does not start RustShot after installing, log out and back in, or reassign the key in System Settings → Keyboard → Shortcuts.

---

### macOS

#### Prerequisites

RustShot captures the screen using the Core Graphics API. macOS requires the **Screen Recording** permission.

> **System Settings → Privacy & Security → Screen Recording → enable RustShot**

The `.app` bundle triggers a permission prompt automatically on the first capture. A bare binary (from the tarball or built from source) does not trigger a prompt — add it manually using the `+` button in that settings pane.

If you dismiss the prompt without granting permission, captures will produce a black image. Open System Settings and enable the permission, then try again.

#### Option A — Pre-built binary tarball (recommended)

Download the latest `.tar.gz` for your chip from the [Releases](../../releases) page:

| File | Chip |
|---|---|
| `rustshot-*-macos-arm64.tar.gz` | Apple Silicon (M1 / M2 / M3 / M4) |
| `rustshot-*-macos-x86_64.tar.gz` | Intel Mac |

Extract and move the binary into place:

```sh
# Replace the filename with the one you downloaded.
tar xzf rustshot-0.1.0-macos-arm64.tar.gz
sudo mv rustshot /usr/local/bin/rustshot
```

Then run it:

```sh
rustshot
```

Because this is a bare binary (not a `.app` bundle), macOS will not prompt for Screen Recording permission automatically. You need to grant it manually: open **System Settings → Privacy & Security → Screen Recording**, click the `+` button, and add the binary. If RustShot does not appear in the list after the first run, see [Troubleshooting](#macos-1).

#### Option B — .app bundle

Download the `.app.tar.gz` for your chip from the [Releases](../../releases) page:

| File | Chip |
|---|---|
| `RustShot-*-macos-arm64.app.tar.gz` | Apple Silicon (M1 / M2 / M3 / M4) |
| `RustShot-*-macos-x86_64.app.tar.gz` | Intel Mac |

Unpack it and drag `RustShot.app` to your `/Applications` folder:

```sh
# Replace the filename with the one you downloaded.
tar xzf RustShot-0.1.0-macos-arm64.app.tar.gz
# Drag the extracted RustShot.app to /Applications in Finder,
# or move it from the terminal:
mv RustShot.app /Applications/
open /Applications/RustShot.app
```

macOS Gatekeeper will show a security dialog on the first open because the app is not notarised. Open **System Settings → Privacy & Security** and click **Open Anyway** (on older macOS releases, you can also right-click the app in Finder and choose **Open**).

The `.app` bundle includes an `Info.plist` with the required `NSScreenCaptureUsageDescription` key. macOS will show a Screen Recording permission prompt on the first capture attempt.

#### Option C — Build from source

See [macOS build](#macos-build) below.

---

### Windows

#### Option A — Pre-built executable (recommended)

Download `rustshot.exe` from the [Releases](../../releases) page and run it directly — no installation required.

For a Start Menu shortcut and `PATH` entry, see Option B.

#### Option B — Install from source with a Start Menu shortcut

Open **PowerShell** and run:

```powershell
git clone https://github.com/TheRealMongi/rustshot.git
cd rustshot
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

`install.ps1` builds a release binary (if `target\release\rustshot.exe` does not already exist), copies it to `%LOCALAPPDATA%\Programs\RustShot` (or `$env:RUSTSHOT_PREFIX`), adds a Start Menu shortcut, and adds that folder to the user `PATH`. Open a new terminal after installation to use `rustshot` from the command line.

**Windows Defender / SmartScreen** may show a warning on the first run because the binary is not signed. Click **More info → Run anyway**.

---

## Build from source

### Prerequisites

All platforms need:

| Tool | Minimum version | Install |
|---|---|---|
| Rust + Cargo | 1.95 | [rustup.rs](https://rustup.rs) |
| Git | any | [git-scm.com](https://git-scm.com) |

#### Linux — additional system packages

Install the development libraries for the graphics and input backends:

**Debian / Ubuntu:**
```sh
sudo apt-get install -y \
  pkg-config \
  libxkbcommon-dev \
  libwayland-dev \
  libx11-dev \
  libxcursor-dev \
  libxi-dev \
  libxrandr-dev \
  libgl1-mesa-dev
```

**Fedora / RHEL:**
```sh
sudo dnf install -y \
  pkgconf-pkg-config \
  libxkbcommon-devel \
  wayland-devel \
  libX11-devel \
  libXcursor-devel \
  libXi-devel \
  libXrandr-devel \
  mesa-libGL-devel
```

**Arch:**
```sh
sudo pacman -S --needed \
  pkgconf libxkbcommon wayland libx11 libxcursor libxi libxrandr mesa
```

#### macOS — additional tools

The Xcode Command Line Tools are required (they provide `clang`, `ar`, and the macOS SDK):

```sh
xcode-select --install
```

No other packages are needed. The `core-graphics` and `core-foundation` crates link against frameworks that ship with the macOS SDK.

#### Windows — additional tools

No extra packages are needed beyond Rust. The `windows-sys` crate links against system DLLs that are present on every supported Windows version (10 and 11).

---

### Linux build

```sh
git clone https://github.com/TheRealMongi/rustshot.git
cd rustshot
cargo build --release
```

The binary is at `target/release/rustshot`. To install it for the current user:

```sh
./install.sh
```

To build a distributable Debian package (requires `dpkg-deb` and `fakeroot`):

```sh
./packaging/build-deb.sh
# Output: dist/rustshot_0.1.0_amd64.deb
```

---

### macOS build

```sh
git clone https://github.com/TheRealMongi/rustshot.git
cd rustshot
cargo build --release
```

The binary is at `target/release/rustshot`. Run it directly:

```sh
./target/release/rustshot
```

A bare binary built this way will not trigger a Screen Recording prompt. Grant permission manually in **System Settings → Privacy & Security → Screen Recording** (add the binary with the `+` button), then run it again. The `.app` bundle produced by `build-mac.sh` handles the prompt automatically.

To build a distributable tarball and `.app` bundle:

```sh
./packaging/build-mac.sh
# Output: dist/rustshot-0.1.0-macos-arm64.tar.gz
#         dist/RustShot-0.1.0-macos-arm64.app.tar.gz
```

The script auto-detects the host chip. To cross-compile for the other architecture, set `RUSTSHOT_TARGET`:

```sh
RUSTSHOT_TARGET=x86_64-apple-darwin ./packaging/build-mac.sh
```

You will need that target installed first:

```sh
rustup target add x86_64-apple-darwin
```

---

### Windows build

Open a **PowerShell** or **Git Bash** window:

```sh
git clone https://github.com/TheRealMongi/rustshot.git
cd rustshot
cargo build --release
```

The binary is at `target\release\rustshot.exe`. Run it directly or use `install.ps1` for a Start Menu shortcut.

To build a shareable standalone executable (run from Git Bash or WSL):

```sh
./packaging/build-exe.sh
# Output: dist/rustshot.exe
#         dist/rustshot-0.1.0-windows-x86_64.exe
```

The `.exe` can be cross-compiled on Linux if you have the `x86_64-pc-windows-gnullvm` Rust target and [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) on `PATH` (or `LLVM_MINGW_BIN` set).

---

## How to take a screenshot

1. Open RustShot from the application menu or Start Menu, or run `rustshot` in a terminal. On KDE Plasma, press **PrintScreen**.
2. Choose a capture mode:
   - **Full Screen** (`1`) — captures the entire desktop.
   - **Select Region** (`2`) — drag the reticle to choose an area, or use the arrow keys; press **Space** to place each corner, **Enter** to confirm, **Esc** or right-click to cancel.
   - **Select Window** (`3`) — click a window thumbnail (or select with the arrow keys and press **Enter**). On KWin, macOS, and Windows, this captures covered windows without raising them; the Linux X11 fallback captures the window drawable directly. **Esc** cancels.
   - `R` cycles the output resolution. Esc cancels the whole picker.
3. The preview opens before anything is saved. The crop aspect-ratio toolbar (with **Reset**) sits at the top, and crop handles are dragged directly on the image. The right panel contains output size and editing tools (on macOS, use `Cmd` in place of `Ctrl`):
   - **Highlight** — place **Circle** or **Box** marks. Circle offers **Freehand** (stroke) and **Ellipse** (drag a shape; Shift locks a perfect circle). Box starts in Freehand (any rectangle); Shift or **Square** locks equal sides. After drawing, click a mark to change its colour or thickness, drag it to move it, or drag a handle to resize it. **Ctrl+Z** undoes the last mark.
   - **Text** — click **Place** then click anywhere on the image, or click **Add**. Each caption has independent text, size, colour, opacity, weight, typeface (Sans, Mono, Classic), plate colour, and plate opacity. Drag a caption to move it; drag a corner or side handle to resize it. **Delete** or **Backspace** removes the selected caption.
   - **Style**, **Shadow**, **Browser**, and **File manager** — open a row to change background, padding, border, shadow, or add a browser or file-manager chrome. Choosing a solid or gradient background adds 60 px of padding when padding is still 0 px; the padding slider adjusts it afterwards.
   - Click any slider's numeric label to type an exact value.
4. **Save PNG** or **Ctrl+S** writes the file. **Save As…** or **Ctrl+Shift+S** picks a path. **Copy** or **Ctrl+C** copies the image to the clipboard. **Ctrl+N** starts a new capture. Closing the preview or pressing **Esc** asks for confirmation if the image has not been saved or copied.

The default save location is the OS Pictures folder followed by `Screenshots` (`~/Pictures/Screenshots`). Each save uses a timestamped filename (`rustshot-YYYY-MM-DD_HH-MM-SS.png`). Saving again in the same preview writes a new file and leaves the earlier one in place.

---

## Troubleshooting capture failures

If a capture fails, the error window offers a **Try again** button.

### Linux

RustShot tries three paths in order:

1. **KWin ScreenShot2** — used on KDE Plasma. Requires the desktop entry to be installed so KWin recognises the restricted interface. If it fails, check that KWin is running and that RustShot's `.desktop` file is in `~/.local/share/applications` or `/usr/share/applications`.
2. **XDG desktop portal** — used on GNOME, Sway, and other desktops. Requires `xdg-desktop-portal` and a matching backend (`xdg-desktop-portal-gnome`, `xdg-desktop-portal-wlr`, etc.) to be running.
3. **X11 fallback** — used when neither of the above is available. Requires a running X11 session.

Set `RUSTSHOT_FORCE_PORTAL=1` to skip KWin on full-screen captures (RustShot tries the XDG portal, then falls back to X11 if the portal fails). With this variable set, capturing a KWin window handle fails immediately instead of calling KWin ScreenShot2.

### macOS

If the screen is captured as a solid black image, the Screen Recording permission has not been granted. Open **System Settings → Privacy & Security → Screen Recording** and enable RustShot.

- If using the `.app` bundle and RustShot does not appear in the list, run it once to trigger the prompt, then check again.
- If using the bare binary or a binary built from source, it will not appear in the list automatically. Click the `+` button, navigate to the binary, and add it manually.

### Windows

If capture fails, verify that no other software (e.g. a DRM overlay or screen-protection tool) is blocking `BitBlt` or `PrintWindow`. Running RustShot as a standard user (not elevated) is the normal case; some capture setups require matching the privilege level of the target window.

---

## Help inside the app

Press **H** on the picker or the preview to open the in-app help panel. **H** or **Esc** closes it.
