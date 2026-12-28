# RustShot

RustShot is a local screenshot tool for Linux and Windows. Open it, choose a full-screen, region, or window capture, review the image, then save or copy a PNG. Nothing is uploaded.

## Requirements

- Rust 1.95 or newer
- A graphical session

On Linux, capture tries KWin ScreenShot2 first, then the XDG desktop portal, then X11. Window listing uses KWin when it is available, and X11 on other desktops. Set `RUSTSHOT_FORCE_PORTAL=1` to use only the portal for a full-screen capture. On KDE Plasma, a window capture stays on ScreenShot2 so a covered window can be captured without bringing it forward.

On Windows, capture copies the desktop or the chosen window through the system graphics APIs.

## Build and test

From the repository root:

```sh
cargo build --release
cargo test
cargo clippy --all-targets -- -W clippy::all
```

The release binary is `target/release/rustshot` on Linux and `target/release/rustshot.exe` on Windows.

Clippy allows `too_many_arguments` and `type_complexity`. The painting helpers and the capture test hook keep their current argument lists.

## Install

### Linux

```sh
./install.sh
```

This builds a release binary if needed, installs it to `~/.local/bin/rustshot`, and adds an application-menu entry. Make sure `~/.local/bin` is on your `PATH`.

On KDE Plasma, PrintScreen starts RustShot after the desktop file is installed. If the shortcut does not appear, log out and back in, or start the picker from the menu or with `rustshot`.

### Windows

In PowerShell, from the repository root:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

This builds a release binary if needed, installs it to `%LOCALAPPDATA%\Programs\RustShot`, adds a Start Menu shortcut, and puts that folder on the user `PATH`. Open a new terminal if you want to run `rustshot` from the command line.

## Share a package

Build the Debian package and the Windows executable from the repository root:

```sh
./packaging/build.sh
```

That writes:

- `dist/rustshot_0.1.0_amd64.deb` for Debian and Ubuntu
- `dist/rustshot.exe` for 64-bit Windows

`./packaging/build-deb.sh` builds only the `.deb`. `./packaging/build-exe.sh` builds only the `.exe`. On Linux, the `.exe` build needs the `x86_64-pc-windows-gnullvm` Rust target and llvm-mingw.

Install the Debian package with:

```sh
sudo apt install ./dist/rustshot_0.1.0_amd64.deb
```

On Windows, send `rustshot.exe`. The recipient can run it directly, or use `install.ps1` after building from source if they want a Start Menu shortcut.

## Take a screenshot

1. Open RustShot from the application menu or Start Menu, or run `rustshot`. On KDE Plasma you can also press PrintScreen.
2. Choose **Full Screen** (`1`), **Select Region** (`2`), or **Select Window** (`3`). `R` cycles the output resolution. Esc cancels.
3. For a region, drag the reticle, or move it with the arrow keys, press Space to set each corner, and press Enter to confirm. Esc or right-click cancels. For a window, click its thumbnail, including a window that another window is covering, or select it with the arrow keys and press Enter. Esc cancels. Window captures keep the window itself, without the compositor shadow, so Style padding and borders wrap the window.
4. The preview opens before anything is saved. Crop controls stay at the top of the preview. Highlight controls stay in the right panel: use **Circle** to mark a detail or **Box** to draw a rectangle. Circle offers **Freehand** for a stroke and **Ellipse** to drag a shape; Shift while dragging locks a perfect circle. A box starts in **Freehand**, so you can drag any width and height. **Square**, or Shift while dragging, locks equal sides. Thickness, colour, and opacity are in the Highlight panel; Freehand, Ellipse or Square, Outline, and Fill appear for the selected highlight tool. After a mark is drawn, click it to change its colour, drag it to another part of the screenshot, or drag a handle to resize it. Thickness can still be changed after a mark is drawn. Ctrl+Z undoes the last mark. **Text** places captions on the screenshot or the padding: open the Text row, click **Place**, then click the styled image, or click **Add**. Each caption keeps its own text, size, colour, opacity, weight, typeface, plate colour, and plate opacity. Sans, Mono, and Classic typefaces are available. Plate opacity can go to zero so the plate is transparent. Drag any caption to move it, or drag a corner or side handle to resize it. Delete removes the selected caption. Text, Style, Shadow, Browser, and File manager start as summary rows; open a row to change those options. Choosing a solid or gradient background adds 60 px of padding, and the padding slider can still change that. Save, Save As, Copy, and New capture stay at the bottom of the right panel.
5. **Save PNG** or Ctrl+S writes the file. **Save As** or Ctrl+Shift+S chooses another path. **Copy** or Ctrl+C copies the image. Ctrl+N starts a new capture. Closing the preview, pressing Esc, or starting a new capture asks first if the screenshot has not been saved or copied. Click any slider's value to type an exact number instead of dragging.

The default folder is `Pictures/Screenshots` in your home folder. The default filename is `rustshot-YYYY-MM-DD_HH-MM-SS.png`. Saving again in the same preview writes a new file and leaves the earlier screenshot in place.

## If capture fails

Nothing is saved. The error window offers **Try again**. On Linux, check that KWin ScreenShot2, the XDG desktop portal, or an X11 display is available, then retry. On Windows, check that RustShot can capture the screen, then retry.

## Help in the app

Press `H` on the picker or the preview. `H` or Esc closes the help panel.
