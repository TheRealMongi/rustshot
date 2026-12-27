# RustShot

RustShot is a local screenshot tool for KDE Plasma. Open it from the application menu or press PrintScreen, choose a full-screen or region capture, review the image, then save or copy a PNG. Nothing is uploaded.

## Requirements

- Rust 1.95 or newer
- A graphical session on Wayland or X11
- KDE Plasma with KWin ScreenShot2, or an XDG desktop portal (`xdg-desktop-portal` plus a desktop backend such as `xdg-desktop-portal-kde`)

Capture tries KWin ScreenShot2 first, then the XDG desktop portal. Set `RUSTSHOT_FORCE_PORTAL=1` to use only the portal.

## Build and test

From the repository root:

```sh
cargo build --release
cargo test
cargo clippy --all-targets -- -W clippy::all
```

The release binary is `target/release/rustshot`.

Clippy allows `too_many_arguments` and `type_complexity`. The painting helpers and the capture test hook keep their current argument lists.

## Install

```sh
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
cp target/release/rustshot ~/.local/bin/rustshot
cp rustshot.desktop ~/.local/share/applications/rustshot.desktop
~/.local/bin/rustshot --export-icon ~/.local/share/icons/hicolor/256x256/apps/rustshot.png
```

Make sure `~/.local/bin` is on your `PATH`.

If `rustshot` is not on the desktop session `PATH`, set `Exec` in the installed desktop file to the full path of `~/.local/bin/rustshot`.

RustShot then appears in the application menu, and PrintScreen starts it. If the shortcut does not appear, log out and back in, or start the picker from the menu or with `rustshot`.

## Take a screenshot

1. Open RustShot from the application menu, press PrintScreen, or run `rustshot`.
2. Choose **Full Screen** (`1`) or **Select Region** (`2`). `R` cycles the output resolution. Esc cancels.
3. For a region, drag the reticle, or move it with the arrow keys, press Space to set each corner, and press Enter to confirm. Esc or right-click cancels.
4. The preview opens before anything is saved. Crop controls stay at the top of the preview. Highlight controls stay in the right panel: use **Circle** to mark a detail or **Box** to draw a rectangle. Circle offers **Freehand** for a stroke and **Ellipse** to drag a shape; Shift while dragging locks a perfect circle. A box starts in **Freehand**, so you can drag any width and height. **Square**, or Shift while dragging, locks equal sides. Thickness, colour, and opacity are in the Highlight panel; Freehand, Ellipse or Square, Outline, and Fill appear for the selected highlight tool. After a mark is drawn, click it to change its colour, drag it to another part of the screenshot, or drag a handle to resize it. Thickness can still be changed after a mark is drawn. Ctrl+Z undoes the last mark. Style, Shadow, Browser, and File manager start as summary rows; open a row to change those options. Save, Save As, Copy, and New capture stay at the bottom of the right panel.
5. **Save PNG** or Ctrl+S writes the file. **Save As** or Ctrl+Shift+S chooses another path. **Copy** or Ctrl+C copies the image. Ctrl+N starts a new capture.

The default folder is `~/Pictures/Screenshots`. The default filename is `rustshot-YYYY-MM-DD_HH-MM-SS.png`.

## If capture fails

Nothing is saved. The error window offers **Try again**. Check that KWin ScreenShot2 or the XDG desktop portal is available, then retry.

## Help in the app

Press `H` on the picker or the preview. `H` or Esc closes the help panel.
