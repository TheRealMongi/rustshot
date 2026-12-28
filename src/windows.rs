//! Window picker: show open windows as thumbnails and capture one without raising it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;

use egui::{
    Align2, Color32, ColorImage, CornerRadius, CursorIcon, Key, Pos2, Rect, ScrollArea, Sense,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use image::RgbaImage;
#[cfg(target_os = "linux")]
use zbus::blocking::{Connection, Proxy};
#[cfg(target_os = "linux")]
use zbus::zvariant::OwnedValue;

use crate::capture;
use crate::theme;
use crate::theme::*;
use crate::widgets::*;

#[cfg(target_os = "linux")]
const KWIN_DEST: &str = "org.kde.KWin";
const THUMB_MAX_W: u32 = 320;
const THUMB_MAX_H: u32 = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct WindowChoice {
    pub handle: String,
    pub title: String,
    pub app: String,
    pub minimized: bool,
    pub width: u32,
    pub height: u32,
}

impl WindowChoice {
    fn detail(&self) -> String {
        let mut parts = Vec::new();
        if !self.app.is_empty() {
            parts.push(self.app.clone());
        }
        if self.width > 0 && self.height > 0 {
            parts.push(format!("{}×{}", self.width, self.height));
        }
        if self.minimized {
            parts.push("Minimised".to_owned());
        }
        if parts.is_empty() {
            "Open window".to_owned()
        } else {
            parts.join("  ·  ")
        }
    }
}

pub struct WindowPickerOptions {
    pub choice_file: PathBuf,
    pub auto_window: Option<String>,
}

enum ThumbUpdate {
    Ready { handle: String, image: ColorImage },
    Failed { handle: String },
}

struct WindowPickerApp {
    windows: Vec<WindowChoice>,
    filter: String,
    selected: usize,
    columns: usize,
    result: Arc<Mutex<Option<WindowChoice>>>,
    load_error: Option<String>,
    thumbs: HashMap<String, ColorImage>,
    textures: HashMap<String, TextureHandle>,
    failed_thumbs: HashMap<String, ()>,
    thumb_rx: Option<Receiver<ThumbUpdate>>,
    thumbs_pending: usize,
    stop_thumbs: Arc<AtomicBool>,
}

/// Convert a WindowsRunner id such as `0_{uuid}` into the KWin capture handle.
pub fn handle_from_runner_id(id: &str) -> Option<String> {
    let id = id.trim();
    let uuid = id
        .rsplit_once('_')
        .map(|(_, rest)| rest)
        .unwrap_or(id)
        .trim();
    if uuid.starts_with('{') && uuid.ends_with('}') && uuid.len() > 2 {
        Some(uuid.to_owned())
    } else if uuid.len() == 36 && uuid.chars().filter(|c| *c == '-').count() == 4 {
        Some(format!("{{{uuid}}}"))
    } else {
        None
    }
}

fn normalize_auto_window(handle: &str) -> String {
    handle_from_runner_id(handle).unwrap_or_else(|| handle.to_owned())
}

pub fn is_rustshot_window(title: &str) -> bool {
    let title = title.trim();
    title == "RustShot" || title.starts_with("RustShot —")
}

#[cfg(target_os = "linux")]
fn map_string(map: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    map.get(key)
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| String::try_from(value).ok())
        .filter(|value| !value.is_empty())
}

#[cfg(target_os = "linux")]
fn map_bool(map: &HashMap<String, OwnedValue>, key: &str) -> bool {
    map.get(key)
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn map_i32(map: &HashMap<String, OwnedValue>, key: &str) -> Option<i32> {
    map.get(key)
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| i32::try_from(value).ok())
}

#[cfg(target_os = "linux")]
fn map_u32_dim(map: &HashMap<String, OwnedValue>, key: &str) -> u32 {
    let Some(value) = map.get(key).and_then(|value| value.try_clone().ok()) else {
        return 0;
    };
    if let Ok(n) = f64::try_from(value.try_clone().unwrap_or_else(|_| value.clone())) {
        return n.max(0.0).round() as u32;
    }
    i32::try_from(value).unwrap_or(0).max(0) as u32
}

#[cfg(target_os = "linux")]
fn window_info(handle: &str) -> HashMap<String, OwnedValue> {
    let Ok(conn) = Connection::session() else {
        return HashMap::new();
    };
    let Ok(proxy) = Proxy::new(&conn, KWIN_DEST, "/KWin", "org.kde.KWin") else {
        return HashMap::new();
    };
    proxy
        .call("getWindowInfo", &(handle,))
        .unwrap_or_else(|_| HashMap::new())
}

#[cfg(target_os = "linux")]
fn keep_window(info: &HashMap<String, OwnedValue>, title: &str) -> bool {
    if title.trim().is_empty() || is_rustshot_window(title) {
        return false;
    }
    if map_bool(info, "skipTaskbar") {
        return false;
    }
    // 1 = desktop, 2 = dock. Normal windows are type 0.
    if matches!(map_i32(info, "type"), Some(1 | 2)) {
        return false;
    }
    true
}

/// List open windows that can be captured without activating them.
pub fn list_windows() -> Result<Vec<WindowChoice>, String> {
    capture::list_platform_windows()
}

/// List windows through KWin. Other desktops fall back to X11 in capture.
#[cfg(target_os = "linux")]
pub(crate) fn list_kwin_windows() -> Result<Vec<WindowChoice>, String> {
    let conn =
        Connection::session().map_err(|e| format!("Could not connect to the session bus: {e}"))?;
    let proxy = Proxy::new(&conn, KWIN_DEST, "/WindowsRunner", "org.kde.krunner1")
        .map_err(|e| format!("Could not list open windows: {e}"))?;
    let found: Vec<(
        String,
        String,
        String,
        i32,
        f64,
        HashMap<String, OwnedValue>,
    )> = proxy
        .call("Match", &("",))
        .map_err(|e| format!("Could not list open windows: {e}"))?;

    let mut windows = Vec::new();
    for (id, caption, desktop_file, _, _, _) in found {
        let Some(handle) = handle_from_runner_id(&id) else {
            continue;
        };
        let info = window_info(&handle);
        let title = map_string(&info, "caption").unwrap_or(caption);
        if !keep_window(&info, &title) {
            continue;
        }
        let app = map_string(&info, "desktopFile")
            .or_else(|| map_string(&info, "resourceClass"))
            .unwrap_or(desktop_file);
        windows.push(WindowChoice {
            handle,
            title,
            app,
            minimized: map_bool(&info, "minimized"),
            width: map_u32_dim(&info, "width"),
            height: map_u32_dim(&info, "height"),
        });
    }
    windows.sort_by(|a, b| {
        a.minimized
            .cmp(&b.minimized)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    windows.dedup_by(|a, b| a.handle == b.handle);
    Ok(windows)
}

fn filtered_indices(windows: &[WindowChoice], filter: &str) -> Vec<usize> {
    let needle = filter.trim().to_lowercase();
    windows
        .iter()
        .enumerate()
        .filter(|(_, window)| {
            needle.is_empty()
                || window.title.to_lowercase().contains(&needle)
                || window.app.to_lowercase().contains(&needle)
        })
        .map(|(index, _)| index)
        .collect()
}

fn color_image_from_rgba(image: &RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    )
}

fn start_thumbnails(
    windows: &[WindowChoice],
    stop: Arc<AtomicBool>,
) -> (Receiver<ThumbUpdate>, usize) {
    let (tx, rx) = mpsc::channel();
    let jobs: Vec<String> = windows.iter().map(|window| window.handle.clone()).collect();
    let pending = jobs.len();
    thread::spawn(move || {
        for handle in jobs {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let update = match capture::take_window_screenshot(&handle) {
                Ok(image) => {
                    let thumb = capture::window_thumbnail(&image, THUMB_MAX_W, THUMB_MAX_H);
                    ThumbUpdate::Ready {
                        handle,
                        image: color_image_from_rgba(&thumb),
                    }
                }
                Err(_) => ThumbUpdate::Failed { handle },
            };
            if tx.send(update).is_err() {
                break;
            }
        }
    });
    (rx, pending)
}

fn ellipsize(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    let mut clipped: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    clipped.push('…');
    clipped
}

fn fit_rect(bounds: Rect, width: f32, height: f32) -> Rect {
    if width <= 0.0 || height <= 0.0 {
        return bounds;
    }
    let scale = (bounds.width() / width).min(bounds.height() / height);
    let size = Vec2::new(width * scale, height * scale);
    Rect::from_center_size(bounds.center(), size)
}

impl WindowPickerApp {
    fn visible(&self) -> Vec<usize> {
        filtered_indices(&self.windows, &self.filter)
    }

    fn choose(&mut self, index: usize, ctx: &egui::Context) {
        if let Some(window) = self.windows.get(index).cloned() {
            self.stop_thumbs.store(true, Ordering::SeqCst);
            if let Ok(mut slot) = self.result.lock() {
                *slot = Some(window);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn ensure_selection_visible(&mut self) {
        let visible = self.visible();
        if visible.is_empty() {
            return;
        }
        if !visible.contains(&self.selected) {
            self.selected = visible[0];
        }
    }

    fn move_selection(&mut self, dx: isize, dy: isize) {
        let visible = self.visible();
        if visible.is_empty() {
            return;
        }
        let columns = self.columns.max(1);
        let current = visible
            .iter()
            .position(|index| *index == self.selected)
            .unwrap_or(0) as isize;
        let next = (current + dx + dy * columns as isize).clamp(0, visible.len() as isize - 1);
        self.selected = visible[next as usize];
    }

    fn poll_thumbs(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.thumb_rx else {
            return;
        };
        let mut arrived = false;
        while let Ok(update) = rx.try_recv() {
            arrived = true;
            self.thumbs_pending = self.thumbs_pending.saturating_sub(1);
            match update {
                ThumbUpdate::Ready { handle, image } => {
                    self.thumbs.insert(handle, image);
                }
                ThumbUpdate::Failed { handle } => {
                    self.failed_thumbs.insert(handle, ());
                }
            }
        }
        if arrived || self.thumbs_pending > 0 {
            ctx.request_repaint();
        }
    }

    fn texture_for(&mut self, ctx: &egui::Context, handle: &str) -> Option<TextureHandle> {
        if let Some(texture) = self.textures.get(handle) {
            return Some(texture.clone());
        }
        let image = self.thumbs.get(handle)?.clone();
        let texture = ctx.load_texture(
            format!("window-thumb-{handle}"),
            image,
            TextureOptions::LINEAR,
        );
        self.textures.insert(handle.to_owned(), texture.clone());
        Some(texture)
    }

    fn draw_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll_thumbs(&ctx);
        self.ensure_selection_visible();

        let rect = ui.max_rect().expand(2.0);
        let p = ui.painter_at(rect);

        p.rect_filled(rect, 0.0, BG1);

        let left = rect.min.x + 32.0;
        let right = rect.max.x - 32.0;
        let top = rect.min.y + 28.0;

        p.text(
            Pos2::new(left, top),
            Align2::LEFT_TOP,
            "Select Window",
            font_semibold(24.0),
            TEXT,
        );
        p.text(
            Pos2::new(left, top + 32.0),
            Align2::LEFT_TOP,
            "Live window thumbnails · Covered or minimized windows stay selectable",
            font_regular(12.5),
            MUTED,
        );

        let shadow_pill =
            Rect::from_min_size(Pos2::new(right - 188.0, top + 6.0), Vec2::new(188.0, 32.0));
        p.rect_filled(shadow_pill, CornerRadius::same(16), CARD);
        p.rect_stroke(
            shadow_pill,
            CornerRadius::same(16),
            Stroke::new(1.0, BORDER),
            StrokeKind::Inside,
        );
        p.text(
            shadow_pill.center(),
            Align2::CENTER_CENTER,
            "No compositor shadow",
            font_medium(12.0),
            MUTED,
        );

        let filter_rect = Rect::from_min_size(
            Pos2::new(shadow_pill.min.x - 16.0 - 320.0, top + 6.0),
            Vec2::new(320.0, 32.0),
        );
        p.rect_filled(filter_rect, CornerRadius::same(16), CARD);
        p.rect_stroke(
            filter_rect,
            CornerRadius::same(16),
            Stroke::new(1.0, BORDER),
            StrokeKind::Inside,
        );
        ui.put(
            filter_rect.shrink2(Vec2::new(12.0, 4.0)),
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("Filter by title or app...")
                .font(font_regular(13.0))
                .text_color(TEXT)
                .frame(egui::Frame::NONE)
                .desired_width(filter_rect.width() - 24.0),
        );

        let grid_rect = Rect::from_min_max(
            Pos2::new(left, top + 72.0),
            Pos2::new(right, rect.max.y - 52.0),
        );

        if let Some(error) = &self.load_error {
            p.text(
                grid_rect.center(),
                Align2::CENTER_CENTER,
                error,
                font_regular(13.5),
                DANGER,
            );
        } else {
            let visible = self.visible();
            if visible.is_empty() {
                p.text(
                    grid_rect.center(),
                    Align2::CENTER_CENTER,
                    if self.windows.is_empty() {
                        "No open windows to capture."
                    } else {
                        "No windows match that filter."
                    },
                    font_regular(13.5),
                    MUTED,
                );
            } else {
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(grid_rect.shrink(12.0))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                let gap = 16.0;
                let min_card_w = 240.0;
                let avail = child.available_width();
                let columns = (((avail + gap) / (min_card_w + gap)).floor() as usize).clamp(1, 3);
                self.columns = columns;
                let card_w = ((avail - gap * (columns.saturating_sub(1) as f32)) / columns as f32)
                    .max(180.0);
                let thumb_h = 148.0;
                let card_h = thumb_h + 72.0;

                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(&mut child, |ui| {
                        let mut row_start = 0;
                        while row_start < visible.len() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for col in 0..columns {
                                    let Some(&index) = visible.get(row_start + col) else {
                                        break;
                                    };
                                    self.draw_card(ui, &ctx, index, card_w, card_h, thumb_h);
                                }
                            });
                            ui.add_space(gap);
                            row_start += columns;
                        }
                    });
            }
        }

        let footer = if self.thumbs_pending > 0 {
            "Click a window   ·   Enter capture   ·   Esc cancel   ·   loading previews…"
        } else {
            "Click a window   ·   Enter capture   ·   Esc cancel"
        };
        p.text(
            Pos2::new(left, rect.max.y - 26.0),
            Align2::LEFT_CENTER,
            footer,
            font_regular(12.0),
            MUTED,
        );
        p.text(
            Pos2::new(right, rect.max.y - 26.0),
            Align2::RIGHT_CENTER,
            "Local only · Window captures exclude compositor shadow",
            font_regular(12.0),
            MUTED,
        );

        let (esc, enter, left_key, right_key, up, down) = ctx.input(|i| {
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
            )
        });
        if esc {
            self.stop_thumbs.store(true, Ordering::SeqCst);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if left_key {
            self.move_selection(-1, 0);
            ctx.request_repaint();
        }
        if right_key {
            self.move_selection(1, 0);
            ctx.request_repaint();
        }
        if up {
            self.move_selection(0, -1);
            ctx.request_repaint();
        }
        if down {
            self.move_selection(0, 1);
            ctx.request_repaint();
        }
        if enter {
            let visible = self.visible();
            if visible.contains(&self.selected) {
                self.choose(self.selected, &ctx);
            } else if let Some(index) = visible.first().copied() {
                self.choose(index, &ctx);
            }
        }
    }

    fn draw_card(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        index: usize,
        card_w: f32,
        card_h: f32,
        thumb_h: f32,
    ) {
        let window = self.windows[index].clone();
        let (card, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
        let selected = self.selected == index;
        if resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
            self.selected = index;
        }
        let fill = if selected || resp.hovered() {
            BG3
        } else {
            CARD
        };
        ui.painter().rect_filled(card, CornerRadius::same(16), fill);
        ui.painter().rect_stroke(
            card,
            CornerRadius::same(16),
            Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected { CYAN } else { BORDER },
            ),
            StrokeKind::Inside,
        );

        ui.painter().text(
            Pos2::new(card.min.x + 14.0, card.min.y + 16.0),
            Align2::LEFT_CENTER,
            ellipsize(&window.title, 26),
            font_semibold(13.0),
            TEXT,
        );
        if window.width > 0 && window.height > 0 {
            ui.painter().text(
                Pos2::new(card.max.x - 14.0, card.min.y + 16.0),
                Align2::RIGHT_CENTER,
                format!("{}×{}", window.width, window.height),
                font_mono(11.0),
                MUTED,
            );
        }

        let thumb_rect = Rect::from_min_size(
            Pos2::new(card.min.x + 12.0, card.min.y + 32.0),
            Vec2::new(card_w - 24.0, thumb_h - 8.0),
        );
        ui.painter()
            .rect_filled(thumb_rect, CornerRadius::same(10), BG0);

        if let Some(texture) = self.texture_for(ctx, &window.handle) {
            let size = texture.resolution_vec2();
            let dest = fit_rect(thumb_rect.shrink(6.0), size.x, size.y);
            ui.painter().image(
                texture.id(),
                dest,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            let icon_rect = Rect::from_center_size(thumb_rect.center(), Vec2::splat(28.0));
            icon(ui.painter(), Icon::Window, icon_rect, MUTED, 1.6);
            let label = if self.failed_thumbs.contains_key(&window.handle) {
                "Preview unavailable"
            } else {
                "Loading preview…"
            };
            ui.painter().text(
                Pos2::new(thumb_rect.center().x, thumb_rect.max.y - 14.0),
                Align2::CENTER_CENTER,
                label,
                font_regular(11.0),
                FAINT,
            );
        }

        if window.minimized {
            let badge = Rect::from_min_size(
                Pos2::new(thumb_rect.min.x + 8.0, thumb_rect.min.y + 8.0),
                Vec2::new(78.0, 20.0),
            );
            ui.painter()
                .rect_filled(badge, CornerRadius::same(6), alpha(BG0, 210));
            ui.painter().text(
                badge.center(),
                Align2::CENTER_CENTER,
                "Minimised",
                font_medium(10.5),
                WARN,
            );
        }

        ui.painter().text(
            Pos2::new(card.min.x + 14.0, card.max.y - 18.0),
            Align2::LEFT_CENTER,
            if selected {
                "Active selection".to_owned()
            } else {
                ellipsize(&window.detail(), 28)
            },
            font_regular(11.5),
            if selected { CYAN } else { MUTED },
        );
        let status = if window.minimized {
            "Minimised"
        } else {
            "Visible"
        };
        ui.painter().text(
            Pos2::new(card.max.x - 14.0, card.max.y - 18.0),
            Align2::RIGHT_CENTER,
            if selected { "Enter" } else { status },
            font_medium(11.5),
            if selected { CYAN } else { MUTED },
        );

        if resp.clicked() {
            self.choose(index, ctx);
        }
    }
}

impl eframe::App for WindowPickerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG1))
            .show(ui, |ui| {
                self.draw_ui(ui);
            });
    }
}

pub fn write_choice(path: &PathBuf, window: &WindowChoice) -> std::io::Result<()> {
    std::fs::write(path, format!("{}\n{}\n", window.handle, window.title))
}

/// Show the window picker. `Ok(Some)` is a choice, `Ok(None)` is a cancel.
pub fn run(opts: WindowPickerOptions) -> Result<Option<WindowChoice>, String> {
    if std::env::var("RUSTSHOT_FAIL_WINDOW").ok().as_deref() == Some("windows") {
        return Err(
            "Could not open the window selection window: forced window-start failure.".to_owned(),
        );
    }

    let listed = list_windows();
    if let Some(handle) = opts.auto_window.as_deref() {
        let handle = normalize_auto_window(handle);
        if let Ok(windows) = &listed {
            if let Some(window) = windows.iter().find(|window| window.handle == handle) {
                write_choice(&opts.choice_file, window)
                    .map_err(|e| format!("Could not write the window choice: {e}"))?;
                return Ok(Some(window.clone()));
            }
        }
        let fallback = WindowChoice {
            handle,
            title: "Selected window".to_owned(),
            app: String::new(),
            minimized: false,
            width: 0,
            height: 0,
        };
        write_choice(&opts.choice_file, &fallback)
            .map_err(|e| format!("Could not write the window choice: {e}"))?;
        return Ok(Some(fallback));
    }

    let (windows, load_error) = match listed {
        Ok(windows) => (windows, None),
        Err(error) => (Vec::new(), Some(error)),
    };
    let selected = 0;
    let result: Arc<Mutex<Option<WindowChoice>>> = Arc::new(Mutex::new(None));
    let app_result = result.clone();
    let stop_thumbs = Arc::new(AtomicBool::new(false));
    let stop_for_app = stop_thumbs.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RustShot — Select Window")
            .with_app_id("rustshot-windows")
            .with_inner_size([1240.0, 800.0])
            .with_min_inner_size([980.0, 680.0])
            .with_icon(theme::app_icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "RustShot",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            let (thumb_rx, thumbs_pending) = if windows.is_empty() {
                (None, 0)
            } else {
                let (rx, pending) = start_thumbnails(&windows, stop_for_app.clone());
                (Some(rx), pending)
            };
            Ok(Box::new(WindowPickerApp {
                windows,
                filter: String::new(),
                selected,
                columns: 1,
                result: app_result,
                load_error,
                thumbs: HashMap::new(),
                textures: HashMap::new(),
                failed_thumbs: HashMap::new(),
                thumb_rx,
                thumbs_pending,
                stop_thumbs: stop_for_app,
            }))
        }),
    )
    .map_err(|e| format!("Could not open the window selection window: {e}"))?;

    stop_thumbs.store(true, Ordering::SeqCst);
    let choice = result.lock().ok().and_then(|slot| slot.clone());
    if let Some(window) = &choice {
        write_choice(&opts.choice_file, window)
            .map_err(|e| format!("Could not write the window choice: {e}"))?;
    }
    Ok(choice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn kwin_listing_still_returns_runner_handles_on_this_desktop() {
        let Ok(windows) = list_kwin_windows() else {
            return;
        };
        assert!(
            windows.iter().all(|window| window.handle.starts_with('{')),
            "KWin handles should stay in the ScreenShot2 form"
        );
    }

    #[test]
    fn runner_ids_become_kwin_handles() {
        assert_eq!(
            handle_from_runner_id("0_{1a208d79-bb43-4bed-837c-395a920f3e05}").as_deref(),
            Some("{1a208d79-bb43-4bed-837c-395a920f3e05}")
        );
        assert_eq!(
            handle_from_runner_id("{1a208d79-bb43-4bed-837c-395a920f3e05}").as_deref(),
            Some("{1a208d79-bb43-4bed-837c-395a920f3e05}")
        );
        assert_eq!(
            handle_from_runner_id("1a208d79-bb43-4bed-837c-395a920f3e05").as_deref(),
            Some("{1a208d79-bb43-4bed-837c-395a920f3e05}")
        );
        assert_eq!(handle_from_runner_id("dolphin"), None);
    }

    #[test]
    fn rustshot_windows_are_excluded_from_the_picker() {
        assert!(is_rustshot_window("RustShot"));
        assert!(is_rustshot_window("RustShot — Preview"));
        assert!(!is_rustshot_window("rustshot — Dolphin"));
    }

    #[test]
    fn filter_matches_title_or_app() {
        let windows = vec![
            WindowChoice {
                handle: "{a}".to_owned(),
                title: "Notes".to_owned(),
                app: "org.kde.kate".to_owned(),
                minimized: false,
                width: 800,
                height: 600,
            },
            WindowChoice {
                handle: "{b}".to_owned(),
                title: "Inbox".to_owned(),
                app: "firefox".to_owned(),
                minimized: true,
                width: 1200,
                height: 800,
            },
        ];
        assert_eq!(filtered_indices(&windows, "kate"), vec![0]);
        assert_eq!(filtered_indices(&windows, "inb"), vec![1]);
        assert_eq!(filtered_indices(&windows, ""), vec![0, 1]);
    }

    #[test]
    fn long_window_titles_are_shortened_on_the_card() {
        assert_eq!(ellipsize("Dolphin", 12), "Dolphin");
        assert_eq!(ellipsize("Screenshots — Dolphin", 12), "Screenshots…");
    }
}
