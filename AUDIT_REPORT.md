# CODEBASE AUDIT REPORT
Generated: 2026-12-26
Auditor: AI Agent
Project: rustshot 0.1.0
Type: Local desktop GUI with CLI stage flags
Stack: Rust 2021, eframe/egui 0.38.1, image 0.25.10, zbus 5.19.0, rfd 0.18.0, arboard 3.7.0
Depth: standard
Scope: Whole repository except `target/` build output. Installed desktop file and live binary were inspected as the distribution surface. No source files were changed.

## Executive Summary

RustShot is a local KDE Plasma screenshot tool. Pressing Print starts a picker, captures the workspace through KWin ScreenShot2 or the XDG portal, optionally opens a region overlay, then shows a preview where the user can crop, resize, style, copy, or save a PNG. The code is a single binary of about 11,200 lines across 14 Rust files. There is no README, no git history, and no CI.

The capture and preview path is implemented and the live preview and picker were visible on this machine. Thirty unit tests pass, but they cover only crop geometry and decoration compositing. Save, capture, overlay, and the supervisor have no automated tests.

The most urgent issue is in the portal fallback: the returned `file://` URI is opened and then deleted with no check that the path is the portal’s own screenshot. A second urgent gap is that full-desktop captures are staged in `/tmp` with default permissions; on this machine those files were mode 664.

The app is usable for its intended local desktop job, but it is not ready to hand to another person: install, shortcut setup, and recovery steps exist only in code and in files outside the repository. The single most important fix is to accept and delete only a portal file under the expected pictures directory, after canonicalising the path.

## Coverage and Limitations

Read in full: `Cargo.toml`, `src/main.rs`, `src/capture.rs`, `src/launcher.rs`, `src/message.rs`, `src/resolution.rs`, `src/theme.rs`, `src/overlay.rs`, `src/crop.rs`.
Read in substantial part: `src/preview.rs` (startup, save, copy, shortcuts, layout, fields, header editor, window setup), `src/widgets.rs` (buttons and icons), `src/decor.rs` (limits, `final_size`, `apply` entry), `src/chrome.rs` (font loading), `src/browser.rs` and `src/filemanager.rs` (module intent and public kinds).
Sampled: remaining preview panel painters, remaining browser and file-manager drawing, `Cargo.lock` direct dependency versions.
Skipped: `target/`, font binary contents beyond license headers.

Commands run: `cargo test --offline` (30 passed), `cargo clippy --offline --all-targets -- -W clippy::all` (33 warnings, exit 0), `cargo fmt --all -- --check` (exit 1, 267 diff hunks). `cargo audit` was not available and no local advisory database was present, so dependency CVEs are Needs verification.

Live UI: the already-open preview was captured at the 1920×1080 desktop (`audit-screenshots/preview-1920.png`). The picker was opened with `--launcher` and captured (`audit-screenshots/launcher-1920.png`), then closed. The preview’s right control column was covered by another window, so sidebar visuals were judged from code. The region overlay and error window were not opened. Widths 375, 768, and 1280 were not captured: this is a fixed desktop window, not a responsive page. There is no light theme.

The workspace is not a git repository, so history and secret scanning of commits were not possible. No `.env` files were found.

## Tool Inventory

- ✓ cargo / rustc 1.100.1 — build, test, and metadata
- ✓ cargo clippy — lint
- ✓ rustfmt — format check
- ✓ spectacle, import, convert, magick — screenshots and crops
- ✓ xdotool — window search (Wayland titles were not found this way)
- ✓ qdbus6 / KWin runner — confirmed the live “RustShot — Preview” window
- ✓ web search and web fetch — UI SDK docs and Domain 7 references
- ✗ cargo-audit — not found. Recommended for dependency advisories
- ✗ git repository — `git rev-parse` failed. No history, no `.gitignore`
- ✗ browser preview — not applicable; this is a native egui app
- Connected MCP servers (X, Canva, Figma, Gmail, Drive, Calendar) were not used. None is a code scanner or accessibility checker for this desktop app.

## Document Inventory

Found:
- `Cargo.toml` — package name, version 0.1.0, description, license MIT, dependencies.
- `Cargo.lock` — 354 package entries; lockfile is committed in the tree.
- `src/main.rs` module comment and `--help` — stage flags and the PrintScreen entry.
- `~/.local/share/applications/rustshot.desktop` — outside the repo. Comment: “Local screenshot picker with region reticle and save preview”. Binds Print. Declares `org.kde.KWin.ScreenShot2`.
- Font license texts under `assets/fonts/` — SIL Open Font License 1.1 for Noto and Liberation Sans.
- `AUDIT_PROMPT.md` and `FIX_PROMPT.md` — audit tooling, not product docs.

Missing:
- README, LICENSE file, CONTRIBUTING, ARCHITECTURE, SECURITY, CHANGELOG, CI workflow, `.gitignore`, `.env.example`.

Purpose: a local screenshot tool for one desktop user. Target user: someone on KDE Plasma who wants a full-screen or region capture, a preview, and a PNG saved on disk. Stack: Rust, egui/eframe, image, zbus, rfd, arboard.

Intent source: inferred. There is no PRD or README. Intent is taken from the Cargo description, the desktop comment, `--help`, and the behaviour in code. Every alignment judgement below uses that inferred intent.

## Codebase Map

```
rustshot/
  Cargo.toml
  Cargo.lock
  assets/rustshot.svg
  assets/fonts/   (Noto Sans, Noto Sans Mono, Liberation Sans, license texts)
  src/
    main.rs         supervisor, CLI stages, session lock
    launcher.rs     mode and resolution picker
    capture.rs      KWin ScreenShot2 and XDG portal
    overlay.rs      fullscreen region selection
    preview.rs      crop, resize, style, save, copy
    crop.rs         crop geometry
    decor.rs        padding, border, shadow, mockup frames
    browser.rs      browser window mockups
    filemanager.rs  file-manager window mockups
    chrome.rs       software chrome drawing and fonts
    widgets.rs      painted buttons and icons
    theme.rs        palette, fonts, app icon
    message.rs      error window
    resolution.rs   HighRes / 720p / 480p
  target/           build output, excluded
```

Classification: desktop application plus a small CLI. Not a web app, API, or library.

Layers:
- Entry and commands: `main.rs` flags `--launcher`, `--overlay`, `--preview`, `--error`, `--capture`, `--export-icon`, `--help`.
- UI: launcher, overlay, preview, error window.
- Capture I/O: D-Bus to KWin or the portal.
- State: in-process egui state; stages communicate through files under the temp directory.
- Tests: unit tests in `crop.rs` and `decor.rs` only.
- Build: Cargo. No CI or packaging manifest in the repo.
- Auth, database, and network API: none.

Size: 14 Rust source files, 11,183 lines. Excludes `target/`.

Domain applicability:
- Security: Applicable. Local file, D-Bus, and clipboard surfaces.
- Interface and experience: Applicable. Graphical UI and CLI help.
- Architecture and quality: Applicable.
- Core workflows: Applicable.
- Requirements alignment: Applicable, against inferred intent.
- Operational readiness: Applicable. Local install and release hygiene.
- Design taste: Applicable. Graphical UI, taste audit left on.

Coverage plan: security-sensitive capture, save, and staging code was read in full. Preview UI was read at the save, shortcut, and layout boundaries and sampled elsewhere. Mockup painters were sampled, not read line by line.

UI SDK: docs at https://ui-sdk.dev/docs.md were read as reference. Setup prompts were not run. The project is egui 0.38.1. UI SDK supports React, Vue, Svelte, Solid, Web Components, and Angular. It does not support egui. There is no `package.json` and no `@ui-sdk` package.

## Findings by Domain

### Security: 6 findings (0 Critical, 1 High, 3 Medium, 1 Low, 1 Info)

[F-001] [HIGH] Portal screenshot path is opened and deleted without a location check
File(s): src/capture.rs (line 223 to 243)
Description: The portal fallback turns the response URI into a path, opens that path as an image, then deletes it. The code comment says the portal always writes into ~/Pictures, but nothing enforces that. A `file://` URI can name any path this user can read. The file is deleted after a successful open.
Evidence: `uri_to_path` only strips `file://` and percent-decodes. `finish_response` calls `image::open(&path)` and then `std::fs::remove_file(&path)`. There is no canonicalise, no prefix check, and no rejection of `..`. Disproof check: the portal is a session service, so a random process should not own `org.freedesktop.portal.Desktop`. That lowers likelihood. It does not add a guard in this code. The delete still follows whatever path the response contains.
Confidence: Confirmed
Recommendation: Accept only a `file://` URI. Canonicalise the path. Require it to stay under the user’s pictures directory, or another directory the portal documents. Refuse symlinks that escape that directory. Delete only after those checks. Add a unit test with a URI outside the allowed directory.
Intent Alignment: Partially meets (capture works; the cleanup step is broader than “remove the portal’s temporary PNG”)

[F-002] [MEDIUM] Staged desktop captures are world-readable in the temp directory
File(s): src/main.rs (line 351 to 354, line 402 to 404, line 430 to 432)
Description: The supervisor stores `full.png` and `crop.png` under `temp_dir()/rustshot-<pid>/` using default directory creation. A screenshot can contain anything that was on screen. If the process is killed, `cleanup` does not run and the files remain.
Evidence: On this machine the live session directory `/tmp/rustshot-77558` was mode 775, and `full.png`, `crop.png`, and `choice.txt` were mode 664. `/tmp` is shared. The supervisor removes the directory only on its normal exit paths.
Confidence: Confirmed
Recommendation: Create the session directory with mode 0700 and write staged PNGs with mode 0600. Remove the directory on startup if a stale `rustshot-<pid>` belongs to a dead pid. Document that a crash can leave a capture in the temp directory until that cleanup runs.
Intent Alignment: Partially meets (the UI says the capture stays local; local here still includes other accounts that can read the temp directory)

[F-003] [MEDIUM] Capture timeout leaves the worker thread running
File(s): src/capture.rs (line 26 to 34)
Description: `take_screenshot` waits 25 seconds, then returns an error. The worker thread is detached. It can still finish a KWin or portal capture after the supervisor has already shown the error and, on retry, started another capture.
Evidence: `std::thread::spawn` sends the result on a channel. `recv_timeout` maps any receive error to “The screenshot portal did not respond in time.” Nothing cancels the worker. The portal path may still delete its file after the caller has given up.
Confidence: Confirmed
Recommendation: Give the worker a cancellation flag or a shorter D-Bus timeout, and ignore a late result. If the portal wrote a file after timeout, delete it only after the same path checks as F-001.
Intent Alignment: Partially meets (a hung portal no longer blocks forever; the abandoned capture is not cleaned up in the caller)

[F-004] [LOW] Session lock can be skipped, and a stale lock is replaced with a check-then-delete
File(s): src/main.rs (line 287 to 313)
Description: If creating the lock file fails for a reason other than “already exists”, the supervisor continues with no lock. If the lock exists, the code reads a pid, and if `/proc/<pid>` is missing it deletes the lock and retries. Two starters can both decide the lock is stale.
Evidence: `acquire_lock` returns `ProceedWithoutLock` on unexpected open errors. Stale removal is `read_to_string`, `/proc` existence, then `remove_file`.
Confidence: Confirmed
Recommendation: Treat unexpected lock errors as failure, or retry. Replace check-then-delete with an exclusive create after removing only a lock whose pid is confirmed dead, and re-check after the delete.
Intent Alignment: Partially meets (a second PrintScreen is usually ignored; the lock is not reliable in the error cases)

[F-005] [INFO] No secrets, no `.env` files, and no network client in source
File(s): src/*.rs, Cargo.toml
Description: A search of `src/` found no `http://`, `https://`, `reqwest`, `ureq`, or raw sockets. No `.env` file exists in the repository. Clipboard and file dialogs stay on the local session.
Evidence: ripgrep over `src/*.rs` for those patterns returned no matches. `find` for `.env` under the repo, excluding `target/`, returned nothing. There is no `.gitignore`, which does not matter until secrets or a git repo exist.
Confidence: Confirmed
Recommendation: Keep network clients out unless a future feature needs them. Add a `.gitignore` for `target/` before the project is put in git.
Intent Alignment: Meets (launcher copy says “100% local — nothing leaves this machine”)

[F-006] [MEDIUM] Save As writes the chosen path without the in-app overwrite confirmation
File(s): src/preview.rs (line 525 to 536, line 550 to 575)
Description: Save asks for a second click when the target exists and this session did not just write it. Save As calls `write_image` as soon as the file dialog returns a path. Whether the native dialog itself asks before replacing a file was not confirmed in this audit.
Evidence: `on_save` sets `Status::ConfirmOverwrite` and returns. `on_save_as` calls `self.write_image(&path)` with no `path.exists()` check. The automated `--auto-save` path in `PreviewApp::ui` also writes without that confirmation (`src/preview.rs` line 3590 to 3596).
Confidence: Needs verification
Recommendation: After the dialog returns, if the path exists and this session did not just save it, use the same confirmation state as Save. Do not rely on the dialog alone. Add a test around the confirmation decision, separate from the native dialog.
Intent Alignment: Partially meets (Save protects an existing file; Save As may not)

### Interface and Experience Design: 11 findings (0 Critical, 0 High, 6 Medium, 5 Low, 0 Info)

Screenshots: `audit-screenshots/launcher-1920.png`, `audit-screenshots/preview-1920.png`. Overlay and error screens were not captured. Visual notes about those two screens are from code and are Needs verification. The preview sidebar was covered by another window in the live capture.

UI SDK option for the findings below: Not beneficial. The project is egui, which UI SDK does not support. Keyboard and focus fixes belong in the existing egui widgets.

[F-007] [MEDIUM] Faint hint text is below WCAG AA contrast
File(s): src/theme.rs (line 24), src/launcher.rs (line 415 to 425, line 411 to 415), src/preview.rs (line 3292 to 3298, line 3429 to 3434)
Description: `FAINT` is `#5b697c`. Measured contrast is 3.48:1 on `BG0` `#090d12` and 3.22:1 on `CARD` `#111720`. Normal text needs 4.5:1. The launcher shortcut hint and the preview footer hint use this colour at about 10 to 11 px.
Evidence: Contrast was calculated from the theme constants with the WCAG relative-luminance formula. `audit-screenshots/launcher-1920.png` shows the shortcut line under the resolution row in a dim grey. `MUTED` `#8b9aad` on `BG0` measures 6.79:1 and is acceptable.
Confidence: Confirmed
Recommendation: Use `MUTED` or a lighter token for any text the user needs to read. Keep `FAINT` only for disabled decoration, and recheck the ratio after the change.
Intent Alignment: Not addressed (no accessibility requirement was written down; the live UI uses the low-contrast token for hints)

[F-008] [MEDIUM] Painted buttons and style chips cannot be reached or activated from the keyboard
File(s): src/widgets.rs (line 296 to 304), src/preview.rs (line 2106 to 2138, line 3445 to 3495)
Description: `button` uses `Sense::click()` and paints hover and press states. It does not request focus, draw a focus ring, or activate on Enter or Space. Preview Save, Save As, Copy, and New capture have some shortcuts, but Browse, style toggles, and many chips do not. A keyboard user cannot operate the styling column.
Evidence: `ui.interact(rect, id, sense)` with click or hover only. Focus handling in preview is limited to text fields (`has_focus` on the filename, folder, size, and header edits). Launcher cards are the exception: they have 1, 2, Tab, arrows, Enter, and Space.
Confidence: Confirmed
Recommendation: Give each painted control a focusable id, a visible focus ring, and Enter/Space activation. Put the preview actions in a tab order that matches the visual order. Keep the current look.
Intent Alignment: Partially meets (the picker is keyboard-operable; the preview editor is mostly pointer-only)

[F-009] [MEDIUM] Region selection has no keyboard path
File(s): src/overlay.rs (line 316 to 398)
Description: The overlay reads pointer press, drag, release, right-click, and Escape. There are no arrow keys to move the reticle and no keyboard way to set the selection rectangle. Aspect chips are pointer clicks. A user who cannot drag cannot complete a region capture.
Evidence: The input block lists `primary_pressed`, `primary_down`, `primary_released`, `secondary_clicked`, Escape, and Shift. No key moves the pointer or confirms a rectangle. The overlay was not opened during this audit, so the live behaviour is inferred from that code.
Confidence: Confirmed
Recommendation: Add arrow-key movement of the reticle, a key to set the first corner and the opposite corner, and Enter to confirm. Keep Escape and right-click as cancel. Show the keys in the instruction pill.
Intent Alignment: Violates (inferred intent includes precision region capture; the only completion path is a pointer drag)

[F-010] [LOW] Preview window cannot be used below 1000×760
File(s): src/preview.rs (line 3670 to 3672)
Description: The preview opens at 1180×900 and will not shrink below 1000×760. On this 1920×1080 desktop that is acceptable. A smaller display, or a tiled half-screen, cannot show the window.
Evidence: `with_min_inner_size([1000.0, 760.0])`. The launcher is fixed at 680×552 (`src/launcher.rs` line 500 to 503).
Confidence: Confirmed
Recommendation: Lower the minimum if the layout can scroll, or document the minimum display size. The sidebar already scrolls, so the floor can likely drop.
Intent Alignment: Partially meets (the desktop preview works at the audited resolution)

[F-011] [MEDIUM] There is no in-app help and no user documentation
File(s): src/launcher.rs (line 418 to 420), src/main.rs (line 61 to 72)
Description: The picker shows a one-line shortcut hint. The preview footer shows crop hints. There is no help screen, and the repository has no README. Heuristic 10 fails. A new user who does not know that Print opens RustShot has no in-repo instructions. The desktop file sets `NoDisplay=true`.
Evidence: No README in the repository root. `--help` lists stage flags, not the capture workflow. `audit-screenshots/launcher-1920.png` shows the shortcut hint, which is useful but is not help for save, crop, or recovery.
Confidence: Confirmed
Recommendation: Add a short help panel on the picker and preview: PrintScreen, region drag, Save, Copy, and what happens if capture fails. Add a README with the same steps. See F-029.
Intent Alignment: Not addressed

[F-012] [LOW] Escape in the preview does not close the window
File(s): src/preview.rs (line 2906 to 2912)
Description: Escape clears an overwrite prompt or an error. It does not close the preview. The picker and the overlay both treat Escape as cancel. The preview relies on the window close button.
Evidence: The Escape branch only sets `status` to `None` for `ConfirmOverwrite` and `Error`.
Confidence: Confirmed
Recommendation: If the capture has not been saved, ask before discarding, then close. If it has been saved or copied, close. Keep Escape as “dismiss this prompt” while a prompt is showing.
Intent Alignment: Partially meets (Escape works on the picker and overlay; preview cancel is inconsistent)

[F-013] [MEDIUM] New capture discards an unsaved screenshot with no confirmation
File(s): src/preview.rs (line 619 to 622, line 2904 to 2905)
Description: New capture, including Ctrl+N, closes the preview with code 20. The supervisor then deletes the staged files and starts again. There is no “discard this capture?” step.
Evidence: `Action::NewCapture` calls `self.finish(ctx, 20)`. The supervisor treats code 20 as a new loop and removes the session files at the start of the next iteration (`src/main.rs` line 360 to 364, line 422 to 424).
Confidence: Confirmed
Recommendation: If the current image has not been saved or copied, confirm before starting a new capture. Skip the confirm after a successful save or copy.
Intent Alignment: Partially meets (starting over is available; an accidental Ctrl+N loses the capture)

[F-014] [LOW] A second launch while RustShot is open exits with no message
File(s): src/main.rs (line 336 to 338)
Description: If the session lock says another instance is running, the supervisor returns success immediately. The user who pressed Print again sees nothing.
Evidence: `LockOutcome::AlreadyRunning => return EXIT_OK`.
Confidence: Confirmed
Recommendation: Raise the existing window, or show a short message that a capture is already in progress.
Intent Alignment: Partially meets (double launch is prevented; the user gets no status)

[F-015] [MEDIUM] The error window always blames the desktop portal
File(s): src/message.rs (line 80 to 85), src/capture.rs (line 41 to 47)
Description: Capture prefers KWin ScreenShot2 and falls back to the portal. The error window always says to check that xdg-desktop-portal is running. A KWin failure, a permission denial, or a disk error can show the same hint.
Evidence: The hint string is constant. `capture_blocking` tries KWin first unless `RUSTSHOT_FORCE_PORTAL` is set. The supervisor passes the capture error text through, but the hint does not change.
Confidence: Confirmed
Recommendation: Show the actual error, which the window already does, and change the hint to match the failure: portal, KWin permission, or “could not stage the capture”.
Intent Alignment: Partially meets (the error text is specific; the recovery hint is not)

[F-016] [LOW] Many preview chips are 22 px tall
File(s): src/preview.rs (line 2106 to 2109)
Description: Header On/Off chips are 22 px high. The Domain 2 checklist asks for 44×44 targets. This is a pointer desktop app, so the rating is Low, but the chips are still small for a trackpad.
Evidence: `Vec2::new(toggle_w, 22.0)` in the mockup header toggle. The theme interact size is 40×36 (`src/theme.rs` line 170), and the header editor comment says a 22 px field must lower that floor.
Confidence: Confirmed
Recommendation: Increase chip height toward 28–32 px where the sidebar allows, and keep the painted hit rect equal to the visible chip.
Intent Alignment: Intent unknown

[F-017] [MEDIUM] The installed app is hidden from the application menu
File(s): ~/.local/share/applications/rustshot.desktop (line 7 to 11)
Description: The desktop entry sets `NoDisplay=true` and binds Print. That matches a shortcut-only tool, but a user who forgets the shortcut cannot find RustShot in the menu. The repository does not contain this desktop file or the install steps.
Evidence: Desktop file read from the user applications directory. `Exec` points at `~/.local/bin/rustshot`. Icon files exist under `~/.local/share/icons/hicolor/`.
Confidence: Confirmed
Recommendation: Either show the app in the menu, or document that Print is the launch key and ship the desktop file in the repository. This is a product choice; see the task list.
Intent Alignment: Partially meets (PrintScreen launch is set up on this machine; discovery depends on knowing that)

Nielsen heuristics:
1. Visibility of system status: Partial. Save, copy, and error states are shown. A second launch is silent (F-014). Capture has no progress UI during the wait.
2. Match with the real world: Pass. Labels say Full Screen, Select Region, Save PNG, Copy.
3. User control and freedom: Partial. Picker and overlay cancel with Escape. Preview Escape does not close (F-012). New capture does not confirm (F-013).
4. Consistency and standards: Partial. Escape means different things. Save confirms overwrite; Save As may not (F-006).
5. Error prevention: Partial. Filename rejects slashes. Overwrite confirm exists for Save. Temp files and portal delete are the weaker points.
6. Recognition over recall: Partial. Picker shortcuts are visible. Preview styling is visible only if the sidebar is on screen. No help (F-011).
7. Flexibility and efficiency: Partial. Picker has number keys. Preview has Ctrl+S, Ctrl+C, Ctrl+N. Region select has no keyboard path (F-009).
8. Aesthetic and minimal design: Pass for the picker (`launcher-1920.png`). Preview is a dense editor, which fits the task.
9. Help users recover from errors: Partial. The error window has Try again. The hint is not always the right next step (F-015).
10. Help and documentation: Fail (F-011).

CLI: `--help` exists and unknown flags exit 2. The help text does not match every implemented flag (F-026). `--capture` ignores its mode argument (F-025).

### Architecture and Code Quality: 7 findings (0 Critical, 1 High, 4 Medium, 2 Low, 0 Info)

[F-018] [HIGH] Capture, save, overlay, and the supervisor have no automated tests
File(s): src/crop.rs (line 400 to 478), src/decor.rs (line 597 to 1182)
Description: `cargo test --offline` ran 30 tests, all in crop geometry and decoration. Nothing tests portal path handling, temp-file permissions, filename rules, overwrite confirmation, resolution parsing, or the supervisor state machine. A regression in save or capture would not be caught.
Evidence: Test attributes exist only in those two files. The run printed `30 passed`. Domain guidance treats missing tests of core behaviour as a release blocker for this tool, even though some unit tests exist.
Confidence: Confirmed
Recommendation: Add unit tests for `uri_to_path` and the new path allow-list, `resolved_target`, `Resolution::parse`, and `Source::parse`. Add a supervisor test with a fake capture if the capture call can be injected. Keep the existing crop and decor tests.
Intent Alignment: Not addressed (no test requirement was written; the core workflow is untested)

[F-019] [MEDIUM] Preview window logic is concentrated in one 3,738-line file
File(s): src/preview.rs
Description: `preview.rs` owns image state, crop interaction, save and copy, file dialogs, and every sidebar painter. That makes the save path hard to test and easy to break when the UI changes.
Evidence: `wc -l` reports 3738 lines. Save, copy, and dialog code sit in the same `impl PreviewApp` as painting (`write_image`, `on_save`, `draw_ui`).
Confidence: Confirmed
Recommendation: Move save, copy, filename, and overwrite rules into a module with no egui types. Leave painting in `preview.rs`. Add the tests from F-018 against that module.
Intent Alignment: Intent unknown

[F-020] [MEDIUM] rustfmt check fails across the source tree
File(s): src/preview.rs, src/filemanager.rs, src/overlay.rs, src/decor.rs, src/widgets.rs, src/chrome.rs, src/browser.rs, src/launcher.rs, src/crop.rs, src/main.rs, src/capture.rs, src/theme.rs, src/message.rs
Description: `cargo fmt --all -- --check` exited 1 with 267 diff hunks. There is no `rustfmt.toml` and no CI job that would have caught the drift. The largest share is `preview.rs` (87 hunks).
Evidence: Format check output counted with `grep -c '^Diff in'`.
Confidence: Confirmed
Recommendation: Run `cargo fmt --all` in a dedicated change, then add a CI or pre-commit check that fails when the tree is unformatted.
Intent Alignment: Not addressed

[F-021] [LOW] Clippy reports 33 warnings, including a loop that returns on the first portal signal
File(s): src/capture.rs (line 199 to 205), and other `src/*.rs` files
Description: `cargo clippy --offline --all-targets -- -W clippy::all` exited 0 with 33 warnings. Most are `too_many_arguments`. `wait_for_response` is flagged `never_loop` because the `for` returns on the first message. That matches “wait for one Response”, but a `while let` or a single `next` would say so. Nothing enforces clippy.
Evidence: Clippy summary from this audit. The never-loop span is `src/capture.rs` lines 199 to 205.
Confidence: Confirmed
Recommendation: Replace the one-shot loop with a single receive. Clean the style warnings or record allowed lints. Run clippy in the same check as tests.
Intent Alignment: Intent unknown

[F-022] [MEDIUM] A failed window launch is treated as the user cancelling
File(s): src/launcher.rs (line 508 to 522), src/main.rs (line 371 to 373), src/message.rs (line 164 to 175)
Description: `eframe::run_native` errors are discarded. If the picker window fails to start, `run` returns `None`, and the supervisor treats any non-zero launcher code as a quiet cancel. The user gets no error window.
Evidence: `let _ = eframe::run_native(...)`. Supervisor: `if launcher_code != Some(EXIT_OK) { cleanup(); return EXIT_OK; }`.
Confidence: Confirmed
Recommendation: Return the `run_native` error. Show the error window when a stage fails to start. Keep exit code 2 for a real user cancel.
Intent Alignment: Partially meets (cancel is quiet, which is intended; a failed launch looks the same)

[F-023] [LOW] Unknown resolution and source strings are accepted silently
File(s): src/resolution.rs (line 29 to 34), src/preview.rs (line 37 to 41), src/main.rs (line 161 to 164)
Description: `Resolution::parse` maps any unknown value to HighRes. `Source::parse` maps anything other than `full` to Region. A mistyped `--resolution` still opens the preview, at native size, with no warning.
Evidence: The match arms end in `_ => Resolution::HighRes` and a boolean that is true only for `full`.
Confidence: Confirmed
Recommendation: For CLI flags, reject unknown values with exit code 2. Keep the lenient parse only for the internal choice file if that file is validated separately.
Intent Alignment: Partially meets

[F-024] [MEDIUM] Cargo.toml declares MIT, but the repository has no LICENSE file
File(s): Cargo.toml (line 6)
Description: The manifest says `license = "MIT"`. There is no LICENSE or COPYING file. Font license texts are present under `assets/fonts/` and state the SIL Open Font License 1.1. A recipient of the source cannot see the project license as a file.
Evidence: `ls LICENSE` failed. Font license headers were read.
Confidence: Confirmed
Recommendation: Add an MIT LICENSE file that matches Cargo.toml, and keep the font license files next to the bundled fonts.
Intent Alignment: Partially meets (the manifest names a license; the license text is missing)

No `unsafe` blocks were found in `src/`. No TODO or FIXME comments were found. Decor limits (`MAX_PAD`, `MAX_RADIUS`, and the shadow caps) bound the styling output size. `final_size` uses saturating arithmetic.

### Core Workflows: 3 findings (0 Critical, 0 High, 2 Medium, 1 Low, 0 Info)

Inferred workflows: launch from Print, choose full screen or region, capture, optionally select a region, preview, save or copy, or start over. Error and retry. Test capture via `--capture`.

[F-025] [MEDIUM] `--capture full|region` ignores the mode and always captures the full desktop
File(s): src/main.rs (line 68 to 69, line 214 to 224)
Description: Help says `rustshot --capture full|region [--output <png>]`. The handler never reads `full` or `region`. It always calls `capture::take_screenshot()`, which captures the workspace. A caller who asks for `region` still gets a full capture, and no overlay runs.
Evidence: The argument loop only looks for `--output`. `take_screenshot` has no mode parameter.
Confidence: Confirmed
Recommendation: Either implement region mode for this flag, or change help to `rustshot --capture [--output <png>]` and reject a mode word. Do not document a mode the code ignores.
Intent Alignment: Deviated (help describes two capture modes; the flag performs one)

[F-026] [MEDIUM] `--help` omits flags the binary accepts
File(s): src/main.rs (line 61 to 72, line 108 to 176)
Description: Implemented flags missing from help: `--source`, `--auto-save`, `--auto-exit-ms`, `--auto-rect`, `--auto-hold-ms`, and `--error`. `--preview` help also omits `--source`. A user or a test script cannot discover the automation flags from `--help`.
Evidence: `print_help` text compared with the match arms in `cmd_overlay` and `cmd_preview`, and with the `--error` branch in `main`.
Confidence: Confirmed
Recommendation: List every public flag, with one example for a non-interactive preview save. Keep internal stage flags marked as internal if they are not for users.
Intent Alignment: Partially meets (help exists; it is incomplete)

[F-027] [LOW] Closing the preview discards an unsaved capture
File(s): src/main.rs (line 422 to 426, line 460 to 465), src/preview.rs (line 3736)
Description: When the preview process ends with a code other than 20, the supervisor deletes the session directory and exits. The window close button ends the preview. There is no “save before closing?” prompt. For a screenshot tool this may be acceptable, but the capture cannot be recovered after close.
Evidence: Supervisor cleanup runs after the preview child returns, unless the code is `EXIT_PREVIEW_NEW_CAPTURE`. Preview `run` returns 0 when the result mutex was never set.
Confidence: Confirmed
Recommendation: If the image was not saved or copied, confirm on window close. If the product wants close-to-discard, say so in the help text.
Intent Alignment: Intent unknown

Traced happy paths from code:
- Full screen: picker writes `full` and a resolution, supervisor captures, saves `full.png`, starts preview with `--source full`.
- Region: supervisor captures, overlay writes `crop.png`, preview opens that crop.
- Save: filename cannot contain slashes; missing `.png` is added; existing files need a second Save click.
- Copy: image is placed on the clipboard; preview stays open.
- Overlay cancel: exit 21, supervisor cleans up and exits quietly.
- Capture error: error window; code 20 retries the loop.

Broken or missing steps are the findings above, plus the portal and temp-file issues in Security. Overlay success was not re-run live in this audit.

### Requirements and Task Alignment

No PRD, README, or task list exists. Every row is inferred.

| Requirement / Task | Source | Status | Notes |
|---|---|---|---|
| Capture the full desktop | Inferred: Cargo description, launcher “Full Screen” | COMPLETE | KWin first, portal fallback. Live preview was open on a region crop, not a fresh full capture. |
| Select a region with a crosshair | Inferred: Cargo description, overlay module comment | PARTIAL | Implemented in `overlay.rs`. Keyboard selection is missing (F-009). Overlay was not opened live. |
| Preview before anything is saved | Inferred: launcher copy | COMPLETE | Live preview window was visible. Save itself was not exercised. |
| Save a PNG to a chosen folder | Inferred: preview save UI | COMPLETE | Code path read. Overwrite confirm exists for Save. Save As needs verification (F-006). |
| Copy the image to the clipboard | Inferred: preview Copy button | COMPLETE | `on_copy` uses arboard. Not exercised live. |
| Stay local; upload nothing | Inferred: launcher badge | COMPLETE | No network client found in `src/`. Temp-file permissions weaken local privacy (F-002). |
| Choose HighRes, 720p, or 480p | Inferred: launcher and resolution module | COMPLETE | Presets never upscale. Unknown strings fall back to HighRes (F-023). |
| Crop and resize in the preview | Inferred: preview module comment | COMPLETE | Crop geometry has tests. Preview interaction was not re-driven in this audit. |
| Optional browser or file-manager frame | Inferred: decor, browser, and file-manager modules | PARTIAL | Code and tests for decor exist. The live sidebar was covered, so the current controls were not visually confirmed. |
| Launch with PrintScreen | Inferred: desktop file | COMPLETE | Desktop file on this machine binds Print. The file is not in the repository. |
| `--capture` test mode | Inferred: `--help` | DEVIATED | Mode argument is ignored (F-025). |
| Document install and use | Inferred: operational need | MISSING | No README (F-029). |

No task list was present, so no DONE / IN PROGRESS rows were scored.

### Operational Readiness and Maintainability: 4 findings (0 Critical, 0 High, 2 Medium, 1 Low, 1 Info)

[F-028] [MEDIUM] There is no README with build, test, or install steps
File(s): repository root
Description: A new contributor cannot learn from the repository how to build, test, install the desktop file, or bind Print. Those steps currently live only on this machine.
Evidence: `README.md` is absent. The live binary is `~/.local/bin/rustshot`, dated 2026-12-26 19:12. The desktop `Exec` line points at that path.
Confidence: Confirmed
Recommendation: Add a README with `cargo build --release`, `cargo test`, where to install the binary, the desktop file contents, the Print shortcut, and the runtime needs: KDE or an XDG desktop portal.
Intent Alignment: Not addressed

[F-029] [MEDIUM] There is no CI, no git history, and no release record
File(s): repository root
Description: The tree is not a git repository. There is no workflow that runs tests, clippy, or rustfmt. The installed binary can drift from the source with no version stamp beyond Cargo.toml 0.1.0.
Evidence: `git rev-parse --is-inside-work-tree` failed. No `.github` directory. Tests and clippy were run by hand in this audit.
Confidence: Confirmed
Recommendation: Put the project in git with a `.gitignore` for `target/`. Add a CI job that runs `cargo test`, `cargo clippy --all-targets -- -D warnings` after the current warnings are fixed or explicitly allowed, and `cargo fmt --check`. Record the installed binary version.
Intent Alignment: Not addressed

[F-030] [INFO] Dependency advisories were not checked
File(s): Cargo.lock
Description: Direct dependencies resolved in the lockfile include eframe 0.38.1, egui 0.38.1, image 0.25.10, fontdue 0.9.5, zbus 5.19.0, rfd 0.18.0, arboard 3.7.0, chrono 0.4.46, dirs 6.0.0, and percent-encoding 2.3.2. `cargo audit` is not installed, and `~/.cargo/advisory-db` was not present. Known-vulnerability status is unverified.
Evidence: Lockfile version lines read during this audit. `command -v cargo-audit` failed.
Confidence: Needs verification
Recommendation: Install cargo-audit in the development environment, with approval, and run it against `Cargo.lock`. Re-run it in CI.
Intent Alignment: Not addressed

[F-031] [LOW] No documented Rust version
File(s): Cargo.toml
Description: The crate builds with rustc 1.100.1 on this machine. There is no `rust-toolchain.toml` and no stated minimum version. Edition is 2021.
Evidence: `rustc --version` printed 1.100.1. No toolchain file in the repository root.
Confidence: Confirmed
Recommendation: Record the minimum Rust version in the README and, if useful, a toolchain file.
Intent Alignment: Not addressed

Configuration is mostly hardcoded, which fits a local desktop tool. `RUSTSHOT_FORCE_PORTAL` is the one runtime switch, and it is not mentioned in `--help`. There is no service to monitor. Logging is `eprintln` on failure.

### Design Taste: 0 findings (0 Critical, 0 High, 0 Medium, 0 Low, 0 Info)

Intended style, inferred from `theme.rs`, the live picker, and the live preview: a dark screenshot studio. Near-black navy surfaces, one orange accent for the primary action, cyan for region and local-status cues, Noto Sans, rounded cards, and a dense preview editor beside the capture. There is no brand document and no reference-product list. The project’s own direction is the standard. A component that fits this dark tool is not a finding just because another product looks different.

The picker matches that direction: two clear mode cards, one selected resolution chip, and a single primary question. The preview canvas puts the capture first. Small uppercase mono labels are used consistently inside the editor. Custom stroke icons share one weight. Motion is a 0.12 s egui animation and short hover lifts, which is restrained.

No component was rated Dated or Inconsistent with evidence strong enough to file a taste finding. Contrast, chip size, and keyboard access are recorded in Domain 2, where accessibility outranks taste. Liquid Glass and other emerging platform looks were not recommended; they would fight this app’s existing dark cards.

Component Ratings:

| Component | Rating | Trend status | Note |
|---|---|---|---|
| Launcher mode cards | Intentional | Established | Clear hierarchy in `launcher-1920.png`. |
| Buttons | Established and fine | Established | One filled primary action; secondary actions are quieter. |
| Resolution and aspect chips | Established and fine | Current | Selected state uses the accent, not colour alone; the label also changes emphasis. |
| Text fields | Established and fine | Established | Filename and folder fields have visible labels above the field. |
| Preview layout | Intentional | Established | Capture on the left, editor on the right. Sidebar was covered in the live shot and judged from code. |
| Typography | Established and fine | Established | Noto Sans with a short size scale. Hint contrast is a Domain 2 issue. |
| Colour | Intentional | Established | Dark-only palette. No light theme was claimed. |
| Icons | Established and fine | Established | One custom stroke set in `widgets.rs`. |
| Status and errors | Established and fine | Established | Saved, copied, error, and overwrite each change the status card. |
| Motion | Established and fine | Established | Short hover and egui animation. No reduced-motion check was found; that is an accessibility follow-up, not a taste defect. |
| Mockup frames | Intentional | Current | Browser and file-manager chrome are product features, not app navigation. |

References used:
- Apple Human Interface Guidelines, Buttons, fetched 2026-12-26. Informed buttons. Established.
- Material Design 3, Buttons guidelines, page current in 2025–2026 results. Informed buttons. Established, with M3 Expressive noted as Current.
- Apple Human Interface Guidelines, Text fields. Informed forms. Established.
- Material Design 3, Text fields guidelines, including the June 2026 expressive note. Informed forms. Current.
- Apple Human Interface Guidelines, Dark Mode, updated 2025. Informed colour. Established.
- Material Design 3, colour contrast. Informed colour. Established.
- Apple Human Interface Guidelines, Typography. Informed type. Established.
- Material Design 3, Typography. Informed type. Established.
- Material Design 3, Cards guidelines. Informed cards. Established.
- Apple Human Interface Guidelines, Layout and Boxes. Informed grouping. Established.
- Material Design 3, Icons. Informed iconography. Established.
- Apple Human Interface Guidelines, Icons. Informed iconography. Established.
- Material Design 3, Segmented buttons and chips. Informed chips. Segmented buttons are fading in M3 Expressive; chips remain Current. This app’s chips fit its own style.
- Apple Human Interface Guidelines, Segmented controls. Informed chips. Established.
- Apple Human Interface Guidelines, Motion and Feedback. Informed motion and status. Established.
- Material Design 3, Motion duration and Snackbar. Informed motion and status. Established.

## Summary Statistics

| Domain | Critical | High | Medium | Low | Info | Total |
|---|---|---|---|---|---|---|
| Security | 0 | 1 | 3 | 1 | 1 | 6 |
| Interface and Experience | 0 | 0 | 6 | 5 | 0 | 11 |
| Architecture and Quality | 0 | 1 | 4 | 2 | 0 | 7 |
| Core Workflows | 0 | 0 | 2 | 1 | 0 | 3 |
| Requirements Alignment | 0 | 0 | 0 | 0 | 0 | 0 |
| Operational Readiness | 0 | 0 | 2 | 1 | 1 | 4 |
| Design Taste | 0 | 0 | 0 | 0 | 0 | 0 |
| TOTAL | 0 | 2 | 17 | 10 | 2 | 31 |

Requirements alignment is reported as a matrix, not as extra findings. Gaps that need work are already filed in the other domains.
