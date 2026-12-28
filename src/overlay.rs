//! Fullscreen region-selection overlay with a precision reticle and pixel loupe.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Key, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2,
};
use image::RgbaImage;

use crate::theme;
use crate::theme::*;
use crate::widgets::*;

pub struct OverlayOptions {
    pub screenshot: PathBuf,
    pub result: PathBuf,
    pub auto_rect: Option<(u32, u32, u32, u32)>,
    pub auto_hold_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AspectLock {
    Free,
    R16x9,
    R9x16,
    R5x4,
    R1x1,
    R4x3,
    R3x2,
    R16x10,
    R21x9,
}

impl AspectLock {
    pub const ALL: [AspectLock; 9] = [
        AspectLock::Free,
        AspectLock::R16x9,
        AspectLock::R9x16,
        AspectLock::R5x4,
        AspectLock::R1x1,
        AspectLock::R4x3,
        AspectLock::R3x2,
        AspectLock::R16x10,
        AspectLock::R21x9,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AspectLock::Free => "Freehand",
            AspectLock::R16x9 => "16:9",
            AspectLock::R9x16 => "9:16",
            AspectLock::R5x4 => "5:4",
            AspectLock::R1x1 => "1:1",
            AspectLock::R4x3 => "4:3",
            AspectLock::R3x2 => "3:2",
            AspectLock::R16x10 => "16:10",
            AspectLock::R21x9 => "21:9",
        }
    }

    /// Width / height, or `None` for unconstrained (freeform) selection.
    pub fn ratio(self) -> Option<f32> {
        match self {
            AspectLock::Free => None,
            AspectLock::R16x9 => Some(16.0 / 9.0),
            AspectLock::R9x16 => Some(9.0 / 16.0),
            AspectLock::R5x4 => Some(5.0 / 4.0),
            AspectLock::R1x1 => Some(1.0),
            AspectLock::R4x3 => Some(4.0 / 3.0),
            AspectLock::R3x2 => Some(3.0 / 2.0),
            AspectLock::R16x10 => Some(16.0 / 10.0),
            AspectLock::R21x9 => Some(21.0 / 9.0),
        }
    }
}

struct AspectBarLayout {
    bar: Rect,
    chips: Vec<(AspectLock, Rect)>,
}

pub struct OverlayApp {
    img: RgbaImage,
    tex: TextureHandle,
    result_path: PathBuf,
    code: Arc<Mutex<Option<i32>>>,
    selection: Option<[f32; 4]>,
    drag_start: Option<Pos2>,
    dragging: bool,
    aspect: AspectLock,
    auto_mode: bool,
    auto_start: Instant,
    auto_hold: Duration,
    auto_done: bool,
    auto_pointer: Option<Pos2>,
    last_pointer: Option<Pos2>,
    /// Last raw pointer sample, used to notice real pointer movement.
    raw_pointer: Option<Pos2>,
    /// Keyboard reticle in image pixels. When set, it overrides the pointer
    /// until the pointer moves again.
    key_cursor: Option<Pos2>,
    /// First corner of a keyboard selection.
    key_anchor: Option<Pos2>,
    /// True after Space has placed the opposite corner.
    key_corner_set: bool,
    cursor_hidden: bool,
    error: Option<String>,
}

fn nudge_reticle(pos: Pos2, dx: f32, dy: f32, iw: f32, ih: f32) -> Pos2 {
    Pos2::new(
        (pos.x + dx).clamp(0.0, iw.max(1.0)),
        (pos.y + dy).clamp(0.0, ih.max(1.0)),
    )
}

fn selection_between(
    start: Pos2,
    cur: Pos2,
    square: bool,
    aspect: AspectLock,
    iw: f32,
    ih: f32,
) -> [f32; 4] {
    if square {
        squared_selection(start, cur, iw, ih)
    } else if let Some(ratio) = aspect.ratio() {
        ratio_selection(start, cur, ratio, iw, ih)
    } else {
        clamp_image_rect([start.x, start.y, cur.x, cur.y], iw, ih)
    }
}

fn selection_ready(sel: [f32; 4]) -> bool {
    (sel[2] - sel[0]) >= 2.5 && (sel[3] - sel[1]) >= 2.5
}

fn clamp_image_rect(rect: [f32; 4], iw: f32, ih: f32) -> [f32; 4] {
    let x0 = rect[0].min(rect[2]).clamp(0.0, iw);
    let x1 = rect[0].max(rect[2]).clamp(0.0, iw);
    let y0 = rect[1].min(rect[3]).clamp(0.0, ih);
    let y1 = rect[1].max(rect[3]).clamp(0.0, ih);
    [x0, y0, x1, y1]
}

fn squared_selection(start: Pos2, cur: Pos2, iw: f32, ih: f32) -> [f32; 4] {
    let dx = cur.x - start.x;
    let dy = cur.y - start.y;
    let side = dx.abs().max(dy.abs()).min(iw).min(ih);
    let ex = start.x + side.copysign(dx);
    let ey = start.y + side.copysign(dy);
    clamp_image_rect([start.x, start.y, ex, ey], iw, ih)
}

/// Locked-aspect selection anchored at `start`. The pointer stays inside the
/// rectangle; the rectangle is clamped so it never leaves the image.
fn ratio_selection(start: Pos2, cur: Pos2, ratio: f32, iw: f32, ih: f32) -> [f32; 4] {
    let dx = cur.x - start.x;
    let dy = cur.y - start.y;
    if dx.abs() < 0.001 && dy.abs() < 0.001 {
        return [start.x, start.y, start.x, start.y];
    }
    let dir_x = if dx < 0.0 { -1.0 } else { 1.0 };
    let dir_y = if dy < 0.0 { -1.0 } else { 1.0 };
    let max_w = if dir_x > 0.0 {
        (iw - start.x).max(0.0)
    } else {
        start.x.max(0.0)
    };
    let max_h = if dir_y > 0.0 {
        (ih - start.y).max(0.0)
    } else {
        start.y.max(0.0)
    };
    let allowed_w = max_w.min(max_h * ratio).max(0.0);
    let wanted_w = dx.abs().max(dy.abs() * ratio);
    let w = wanted_w.clamp(0.0, allowed_w);
    let h = w / ratio;
    let ex = start.x + dir_x * w;
    let ey = start.y + dir_y * h;
    clamp_image_rect([start.x, start.y, ex, ey], iw, ih)
}

fn img_to_screen(screen: Rect, iw: f32, ih: f32, ix: f32, iy: f32) -> Pos2 {
    Pos2::new(
        screen.min.x + ix / iw * screen.width(),
        screen.min.y + iy / ih * screen.height(),
    )
}

fn screen_to_img(screen: Rect, iw: f32, ih: f32, p: Pos2) -> Pos2 {
    Pos2::new(
        (p.x - screen.min.x) / screen.width().max(1.0) * iw,
        (p.y - screen.min.y) / screen.height().max(1.0) * ih,
    )
}

fn screen_rect_of(screen: Rect, iw: f32, ih: f32, r: [f32; 4]) -> Rect {
    let a = img_to_screen(screen, iw, ih, r[0], r[1]);
    let b = img_to_screen(screen, iw, ih, r[2], r[3]);
    Rect::from_min_max(a, b)
}

fn uv_rect_of(iw: f32, ih: f32, r: [f32; 4]) -> Rect {
    Rect::from_min_max(
        Pos2::new((r[0] / iw).clamp(0.0, 1.0), (r[1] / ih).clamp(0.0, 1.0)),
        Pos2::new((r[2] / iw).clamp(0.0, 1.0), (r[3] / ih).clamp(0.0, 1.0)),
    )
}

impl OverlayApp {
    fn finish(&self, ctx: &egui::Context, code: i32) {
        if let Ok(mut c) = self.code.lock() {
            *c = Some(code);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn save_selection(&self, ctx: &egui::Context) -> bool {
        let Some(sel) = self.selection else {
            return false;
        };
        let iw = self.img.width();
        let ih = self.img.height();
        let x0 = sel[0].round().clamp(0.0, iw as f32) as u32;
        let y0 = sel[1].round().clamp(0.0, ih as f32) as u32;
        let x1 = sel[2].round().clamp(0.0, iw as f32) as u32;
        let y1 = sel[3].round().clamp(0.0, ih as f32) as u32;
        if x1 <= x0 || y1 <= y0 {
            return false;
        }
        let w = x1 - x0;
        let h = y1 - y0;
        let crop = image::imageops::crop_imm(&self.img, x0, y0, w, h).to_image();
        if let Some(parent) = self.result_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match crop.save(&self.result_path) {
            Ok(()) => {
                self.finish(ctx, 0);
                true
            }
            Err(e) => {
                // Keep the overlay open so the user can try again.
                eprintln!("rustshot: failed to save crop: {e}");
                false
            }
        }
    }

    fn draw_chip(
        p: &egui::Painter,
        pos: Pos2,
        anchor: Align2,
        text: &str,
        font: egui::FontId,
        fg: Color32,
        bg: Color32,
        border: Color32,
        pad_x: f32,
        height: f32,
    ) -> Rect {
        let g = p.layout_no_wrap(text.to_owned(), font, fg);
        let w = g.size().x + pad_x * 2.0;
        let rect = anchor.anchor_size(pos, Vec2::new(w, height));
        // shadow
        for i in 1..=3 {
            p.rect_filled(
                rect.expand(i as f32 * 1.2).translate(Vec2::new(0.0, 2.0)),
                CornerRadius::same(8 + i as u8),
                Color32::from_rgba_unmultiplied(0, 0, 0, 14 - i as u8 * 3),
            );
        }
        p.rect_filled(rect, CornerRadius::same(8), bg);
        p.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        p.galley(
            Pos2::new(rect.min.x + pad_x, rect.center().y - g.size().y / 2.0),
            g,
            fg,
        );
        rect
    }

    fn aspect_bar_layout(&self, p: &egui::Painter, screen: Rect) -> AspectBarLayout {
        let bar_h = 30.0;
        let chip_h = 22.0;
        let pad_l = 13.0;
        let pad_r = 9.0;
        let label_gap = 8.0;
        let chip_gap = 4.0;
        let chip_pad_x = 8.0;
        let label = "ASPECT";
        let label_w = p
            .layout_no_wrap(label.to_owned(), font_mono(9.5), MUTED)
            .size()
            .x;
        let chip_widths: Vec<f32> = AspectLock::ALL
            .iter()
            .map(|lock| {
                p.layout_no_wrap(lock.label().to_owned(), font_semibold(11.5), TEXT)
                    .size()
                    .x
                    + chip_pad_x * 2.0
            })
            .collect();
        let chips_w: f32 = chip_widths.iter().sum::<f32>()
            + chip_gap * (AspectLock::ALL.len().saturating_sub(1)) as f32;
        let total_w = pad_l + label_w + label_gap + chips_w + pad_r;

        let cy = screen.max.y - 18.0 - bar_h / 2.0;
        let bar =
            Rect::from_center_size(Pos2::new(screen.center().x, cy), Vec2::new(total_w, bar_h));
        let mut x = bar.min.x + pad_l + label_w + label_gap;
        let mut chips = Vec::with_capacity(AspectLock::ALL.len());
        for (lock, width) in AspectLock::ALL.into_iter().zip(chip_widths) {
            let rect = Rect::from_min_size(
                Pos2::new(x, bar.center().y - chip_h / 2.0),
                Vec2::new(width, chip_h),
            );
            chips.push((lock, rect));
            x += width + chip_gap;
        }
        AspectBarLayout { bar, chips }
    }
}

impl eframe::App for OverlayApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let screen = ui.max_rect();
        let iw = self.img.width() as f32;
        let ih = self.img.height() as f32;
        let p = ui.painter_at(screen);
        let aspect_layout = self.aspect_bar_layout(&p, screen);

        // Hide the OS cursor; the drawn reticle is the pointer.
        if !self.cursor_hidden {
            self.cursor_hidden = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(false));
        }
        ctx.set_cursor_icon(CursorIcon::None);

        if self.auto_mode && !self.auto_done {
            ctx.request_repaint_after(Duration::from_millis(30));
        }

        // ── Input ────────────────────────────────────────────────────────────
        let (
            primary_pressed,
            primary_down,
            primary_released,
            secondary_clicked,
            esc,
            shift,
            pointer_pos,
            arrow_left,
            arrow_right,
            arrow_up,
            arrow_down,
            space,
            enter,
        ) = ctx.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.secondary_clicked(),
                i.key_pressed(Key::Escape),
                i.modifiers.shift,
                i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Space),
                i.key_pressed(Key::Enter),
            )
        });

        if esc || (secondary_clicked && !self.auto_mode) {
            self.finish(&ctx, 21);
            return;
        }

        // Raw pointer in image coordinates, clamped to the capture.
        let live_img_pointer = pointer_pos.map(|p| {
            let ip = screen_to_img(screen, iw, ih, p);
            Pos2::new(ip.x.clamp(0.0, iw.max(1.0)), ip.y.clamp(0.0, ih.max(1.0)))
        });
        let pointer_moved = match (self.raw_pointer, live_img_pointer) {
            (Some(prev), Some(now)) => (prev.x - now.x).abs() > 0.5 || (prev.y - now.y).abs() > 0.5,
            _ => false,
        };
        if live_img_pointer.is_some() {
            self.raw_pointer = live_img_pointer;
            // A real pointer move returns the reticle to the mouse, unless a
            // keyboard selection is already in progress.
            if pointer_moved && self.key_anchor.is_none() {
                self.key_cursor = None;
                self.last_pointer = live_img_pointer;
            } else if self.key_cursor.is_none() {
                self.last_pointer = live_img_pointer;
            }
        }

        // Aspect-ratio toolbar: clicks choose a lock and never start a drag.
        let pointer_over_aspect = pointer_pos
            .map(|pos| aspect_layout.bar.expand(3.0).contains(pos))
            .unwrap_or(false);
        let mut hovered_aspect: Option<AspectLock> = None;
        if !self.auto_mode {
            for (lock, rect) in &aspect_layout.chips {
                let id = ui.scope_id().with(("rustshot_aspect_option", lock.label()));
                let resp = ui.interact(*rect, id, Sense::click());
                if resp.hovered() {
                    hovered_aspect = Some(*lock);
                }
                if resp.clicked() {
                    self.aspect = *lock;
                    self.error = None;
                }
            }
        }

        if !self.auto_mode {
            if primary_pressed && !pointer_over_aspect {
                if let Some(ip) = live_img_pointer {
                    self.dragging = true;
                    self.drag_start = Some(ip);
                    self.selection = Some([ip.x, ip.y, ip.x, ip.y]);
                    self.error = None;
                    self.key_cursor = None;
                    self.key_anchor = None;
                    self.key_corner_set = false;
                }
            }
            if self.dragging && primary_down {
                if let (Some(start), Some(cur)) = (self.drag_start, live_img_pointer) {
                    self.selection =
                        Some(selection_between(start, cur, shift, self.aspect, iw, ih));
                }
            }
            if primary_released && self.dragging {
                self.dragging = false;
                if let Some(sel) = self.selection {
                    if selection_ready(sel) {
                        if !self.save_selection(&ctx) {
                            self.error =
                                Some("Could not write the cropped image. Try again.".to_owned());
                        }
                        return;
                    } else {
                        // A simple click: reset and wait for a real drag.
                        self.selection = None;
                        self.drag_start = None;
                    }
                }
            }

            // Keyboard path: arrows move the reticle, Space sets corners, Enter confirms.
            if !self.dragging {
                let step = if shift { 10.0 } else { 1.0 };
                let mut dx = 0.0;
                let mut dy = 0.0;
                if arrow_left {
                    dx -= step;
                }
                if arrow_right {
                    dx += step;
                }
                if arrow_up {
                    dy -= step;
                }
                if arrow_down {
                    dy += step;
                }
                let center = Pos2::new(iw * 0.5, ih * 0.5);
                if dx != 0.0 || dy != 0.0 {
                    let base = self
                        .key_cursor
                        .or(live_img_pointer)
                        .or(self.last_pointer)
                        .unwrap_or(center);
                    let next = nudge_reticle(base, dx, dy, iw, ih);
                    self.key_cursor = Some(next);
                    self.last_pointer = Some(next);
                    if let Some(anchor) = self.key_anchor {
                        if !self.key_corner_set {
                            self.selection =
                                Some(selection_between(anchor, next, shift, self.aspect, iw, ih));
                        }
                    }
                }
                if space {
                    let cur = self
                        .key_cursor
                        .or(live_img_pointer)
                        .or(self.last_pointer)
                        .unwrap_or(center);
                    self.key_cursor = Some(cur);
                    self.last_pointer = Some(cur);
                    if self.key_anchor.is_none() {
                        self.key_anchor = Some(cur);
                        self.key_corner_set = false;
                        self.selection = Some([cur.x, cur.y, cur.x, cur.y]);
                        self.error = None;
                    } else if let Some(anchor) = self.key_anchor {
                        self.selection =
                            Some(selection_between(anchor, cur, shift, self.aspect, iw, ih));
                        self.key_corner_set = true;
                    }
                }
                if enter {
                    if let Some(sel) = self.selection {
                        if selection_ready(sel) {
                            if !self.save_selection(&ctx) {
                                self.error = Some(
                                    "Could not write the cropped image. Try again.".to_owned(),
                                );
                            }
                            return;
                        }
                    }
                }
            }
        }

        // Auto-test mode: hold briefly so the overlay can be inspected, then crop.
        if self.auto_mode && !self.auto_done && self.auto_start.elapsed() >= self.auto_hold {
            self.auto_done = true;
            if !self.save_selection(&ctx) {
                self.error = Some("Could not write the cropped image.".to_owned());
            }
            return;
        }

        // ── Compute pointer used for the reticle/loupe ───────────────────────
        let pointer_img = if self.auto_mode {
            self.auto_pointer
                .or_else(|| {
                    self.selection
                        .map(|s| Pos2::new((s[0] + s[2]) * 0.5, (s[1] + s[3]) * 0.5))
                })
                .unwrap_or_else(|| Pos2::new(iw * 0.5, ih * 0.5))
        } else {
            self.key_cursor
                .or(self.last_pointer)
                .unwrap_or_else(|| Pos2::new(iw * 0.5, ih * 0.5))
        };
        let pointer = img_to_screen(screen, iw, ih, pointer_img.x, pointer_img.y);
        let pointer_clamped = Pos2::new(
            pointer.x.clamp(screen.min.x, screen.max.x),
            pointer.y.clamp(screen.min.y, screen.max.y),
        );

        // ── Painting ─────────────────────────────────────────────────────────
        let tex = self.tex.id();
        let uv_full = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));

        // Frozen screenshot
        p.image(tex, screen, uv_full, Color32::WHITE);

        // Dim everything outside the selection
        p.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(4, 7, 12, 136));

        let selection = self.selection.map(|s| clamp_image_rect(s, iw, ih));

        // Undimmed selection image
        if let Some(sel) = selection {
            let sr = screen_rect_of(screen, iw, ih, sel);
            if sr.width() > 0.5 && sr.height() > 0.5 {
                p.image(tex, sr, uv_rect_of(iw, ih, sel), Color32::WHITE);
            }
        }

        // Ruler ticks along top and left edges (every 100 image pixels)
        let tick_shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 110);
        let tick_color = Color32::from_rgba_unmultiplied(255, 255, 255, 82);
        {
            let step = 100.0;
            let mut x = 0.0;
            while x <= iw + 0.1 {
                let sp = img_to_screen(screen, iw, ih, x, 0.0);
                let major = ((x as i32) % 500) == 0;
                let len = if major { 10.0 } else { 5.0 };
                p.line_segment(
                    [sp, sp + Vec2::new(0.0, len + 1.0)],
                    Stroke::new(2.2, tick_shadow),
                );
                p.line_segment([sp, sp + Vec2::new(0.0, len)], Stroke::new(1.0, tick_color));
                x += step;
            }
            let mut y = 0.0;
            while y <= ih + 0.1 {
                let sp = img_to_screen(screen, iw, ih, 0.0, y);
                let major = ((y as i32) % 500) == 0;
                let len = if major { 10.0 } else { 5.0 };
                p.line_segment(
                    [sp, sp + Vec2::new(len + 1.0, 0.0)],
                    Stroke::new(2.2, tick_shadow),
                );
                p.line_segment([sp, sp + Vec2::new(len, 0.0)], Stroke::new(1.0, tick_color));
                y += step;
            }
        }

        // Hide the reticle, guides, and loupe while hovering the aspect bar so
        // the toolbar stays clean and easy to click.
        let show_pointer_tools = self.auto_mode || self.dragging || !pointer_over_aspect;

        // Full-screen reticle guide lines through the pointer
        if show_pointer_tools {
            let gap = 11.0;
            let guide_shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 130);
            let guide = Color32::from_rgba_unmultiplied(112, 212, 250, 135);
            let px = pointer_clamped.x.floor() + 0.5;
            let py = pointer_clamped.y.floor() + 0.5;

            let segs_h = [
                (
                    Pos2::new(screen.min.x, py),
                    Pos2::new((px - gap).max(screen.min.x), py),
                ),
                (
                    Pos2::new((px + gap).min(screen.max.x), py),
                    Pos2::new(screen.max.x, py),
                ),
            ];
            let segs_v = [
                (
                    Pos2::new(px, screen.min.y),
                    Pos2::new(px, (py - gap).max(screen.min.y)),
                ),
                (
                    Pos2::new(px, (py + gap).min(screen.max.y)),
                    Pos2::new(px, screen.max.y),
                ),
            ];
            for (a, b) in segs_h.into_iter().chain(segs_v) {
                if (b.x - a.x).abs() > 0.1 || (b.y - a.y).abs() > 0.1 {
                    p.line_segment([a, b], Stroke::new(2.4, guide_shadow));
                    p.line_segment([a, b], Stroke::new(1.0, guide));
                }
            }
        }

        // Selection frame
        if let Some(sel) = selection {
            let sr = screen_rect_of(screen, iw, ih, sel);
            if sr.width() >= 1.0 && sr.height() >= 1.0 {
                // dark outer halo
                p.rect_stroke(
                    sr.expand(1.5),
                    CornerRadius::same(1),
                    Stroke::new(4.0, Color32::from_rgba_unmultiplied(0, 0, 0, 105)),
                    StrokeKind::Middle,
                );
                // accent frame
                p.rect_stroke(
                    sr,
                    CornerRadius::same(1),
                    Stroke::new(2.0, ACCENT),
                    StrokeKind::Middle,
                );
                // corner handles
                let handle = 9.0;
                for c in [
                    sr.left_top(),
                    sr.right_top(),
                    sr.left_bottom(),
                    sr.right_bottom(),
                ] {
                    let hr = Rect::from_center_size(c, Vec2::splat(handle));
                    p.rect_filled(
                        hr.expand(1.5),
                        CornerRadius::same(3),
                        Color32::from_rgba_unmultiplied(0, 0, 0, 130),
                    );
                    p.rect_filled(hr, CornerRadius::same(2), ACCENT_HOT);
                    p.rect_stroke(
                        hr,
                        CornerRadius::same(2),
                        Stroke::new(1.0, Color32::from_rgb(255, 190, 150)),
                        StrokeKind::Inside,
                    );
                }

                // size chip above top-left corner
                let w_px = (sel[2] - sel[0]).round().max(0.0) as i64;
                let h_px = (sel[3] - sel[1]).round().max(0.0) as i64;
                let text = format!("{w_px} × {h_px} px");
                let chip_w = p
                    .layout_no_wrap(text.clone(), font_semibold(13.0), TEXT)
                    .size()
                    .x
                    + 24.0;
                let chip_h = 28.0;
                let mut cx = sr.min.x.max(screen.min.x + 8.0);
                cx = cx.min((screen.max.x - chip_w - 8.0).max(screen.min.x + 8.0));
                let mut cy = sr.min.y - chip_h - 10.0;
                if cy < screen.min.y + 68.0 {
                    cy = (sr.min.y + 10.0).min(screen.max.y - chip_h - 8.0);
                }
                if cy < screen.min.y + 8.0 {
                    cy = screen.min.y + 8.0;
                }
                Self::draw_chip(
                    &p,
                    Pos2::new(cx, cy),
                    Align2::LEFT_TOP,
                    &text,
                    font_semibold(13.0),
                    TEXT,
                    Color32::from_rgba_unmultiplied(10, 14, 20, 238),
                    alpha(ACCENT, 210),
                    12.0,
                    chip_h,
                );
            }
        }

        if show_pointer_tools {
            // Pointer reticle (on top of selection frame)
            let stroke_black = Stroke::new(4.0, Color32::from_rgba_unmultiplied(0, 0, 0, 120));
            let stroke_ring = Stroke::new(1.8, ACCENT_HOT);
            p.circle_stroke(pointer_clamped, 9.5, stroke_black);
            p.circle_stroke(pointer_clamped, 9.5, stroke_ring);
            // outer ticks at the cardinal points
            for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let a = pointer_clamped + Vec2::new(dx * 12.5, dy * 12.5);
                let b = pointer_clamped + Vec2::new(dx * 17.0, dy * 17.0);
                p.line_segment(
                    [a, b],
                    Stroke::new(3.4, Color32::from_rgba_unmultiplied(0, 0, 0, 120)),
                );
                p.line_segment([a, b], Stroke::new(1.8, ACCENT_HOT));
            }
            p.circle_filled(
                pointer_clamped,
                3.4,
                Color32::from_rgba_unmultiplied(0, 0, 0, 140),
            );
            p.circle_filled(pointer_clamped, 2.1, Color32::WHITE);

            // Pixel loupe card
            self.draw_loupe(&p, tex, screen, pointer_clamped, pointer_img, iw, ih);
        }

        // Top instruction pill
        let instruction: String = if self.auto_mode {
            "Region selection  ·  the bright area will be captured".to_owned()
        } else if self.key_corner_set {
            "Enter confirms the region   ·   Esc or right-click to cancel".to_owned()
        } else if self.key_anchor.is_some() {
            "Arrows move the opposite corner   ·   Space sets it   ·   Enter confirms   ·   Esc cancels"
                .to_owned()
        } else if let Some(ratio) = self.aspect.ratio() {
            let square = (ratio - 1.0).abs() < 0.001;
            if self.dragging {
                if square {
                    "Release to capture   ·   1:1 locked   ·   Esc to cancel".to_owned()
                } else {
                    format!(
                        "Release to capture   ·   {} locked   ·   Shift for a square   ·   Esc to cancel",
                        self.aspect.label()
                    )
                }
            } else if square {
                "Drag or arrows, Space, Enter for a 1:1 square   ·   Esc or right-click to cancel"
                    .to_owned()
            } else {
                format!(
                    "Drag or arrows, Space, Enter for {}   ·   Shift for a square   ·   Esc or right-click to cancel",
                    self.aspect.label()
                )
            }
        } else if self.dragging {
            "Release to capture   ·   Hold Shift for a square   ·   Esc to cancel".to_owned()
        } else {
            "Drag, or arrows · Space sets corners · Enter confirms · Esc or right-click cancels"
                .to_owned()
        };
        let instr_font = font_medium(13.5);
        let ig = p.layout_no_wrap(instruction, instr_font, TEXT);
        let pill_h = 38.0;
        let pill_w = ig.size().x + 22.0 + 18.0 + 10.0 + 22.0;
        let pill = Rect::from_center_size(
            Pos2::new(screen.center().x, screen.min.y + 22.0 + pill_h / 2.0),
            Vec2::new(pill_w, pill_h),
        );
        for i in (1..=5).rev() {
            p.rect_filled(
                pill.expand(i as f32 * 1.6).translate(Vec2::new(0.0, 3.0)),
                CornerRadius::same(19 + i as u8),
                Color32::from_rgba_unmultiplied(0, 0, 0, (12 - i * 2).max(0) as u8),
            );
        }
        p.rect_filled(
            pill,
            CornerRadius::same(19),
            Color32::from_rgba_unmultiplied(17, 19, 24, 236),
        );
        p.rect_stroke(
            pill,
            CornerRadius::same(19),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 34)),
            StrokeKind::Inside,
        );
        let icon_rect = Rect::from_center_size(
            Pos2::new(pill.min.x + 22.0, pill.center().y),
            Vec2::splat(17.0),
        );
        icon(&p, Icon::Crosshair, icon_rect, ACCENT, 1.8);
        p.galley(
            Pos2::new(
                pill.min.x + 22.0 + 18.0 + 10.0,
                pill.center().y - ig.size().y / 2.0,
            ),
            ig,
            TEXT,
        );

        // Error banner (if a save failed)
        if let Some(err) = &self.error {
            let eg = p.layout_no_wrap(
                err.clone(),
                font_medium(13.0),
                Color32::from_rgb(255, 225, 225),
            );
            let bw = eg.size().x + 20.0 + 18.0 + 10.0 + 20.0;
            let banner = Rect::from_center_size(
                Pos2::new(screen.center().x, pill.max.y + 16.0 + 15.0),
                Vec2::new(bw, 34.0),
            );
            p.rect_filled(
                banner,
                CornerRadius::same(10),
                Color32::from_rgba_unmultiplied(70, 26, 30, 245),
            );
            p.rect_stroke(
                banner,
                CornerRadius::same(10),
                Stroke::new(1.0, DANGER),
                StrokeKind::Inside,
            );
            icon(
                &p,
                Icon::Alert,
                Rect::from_center_size(
                    Pos2::new(banner.min.x + 20.0, banner.center().y),
                    Vec2::splat(16.0),
                ),
                DANGER,
                1.7,
            );
            p.galley(
                Pos2::new(
                    banner.min.x + 20.0 + 18.0 + 10.0,
                    banner.center().y - eg.size().y / 2.0,
                ),
                eg,
                Color32::from_rgb(255, 225, 225),
            );
        }

        // Bottom-left brand pill
        {
            let label_font = font_mono(9.5);
            let label_g = p.layout_no_wrap("REGION CAPTURE".to_owned(), label_font, MUTED);
            let name_font = font_semibold(12.5);
            let name_g = p.layout_no_wrap("RustShot".to_owned(), name_font, TEXT_SOFT);
            let w = 10.0 + 20.0 + 8.0 + name_g.size().x + 9.0 + 1.0 + 9.0 + label_g.size().x + 12.0;
            let h = 30.0;
            let pr = Rect::from_min_size(
                Pos2::new(screen.min.x + 18.0, screen.max.y - 18.0 - h),
                Vec2::new(w, h),
            );
            p.rect_filled(
                pr,
                CornerRadius::same(15),
                Color32::from_rgba_unmultiplied(17, 19, 24, 208),
            );
            p.rect_stroke(
                pr,
                CornerRadius::same(15),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
                StrokeKind::Inside,
            );
            brand_mark(
                &p,
                Rect::from_center_size(
                    Pos2::new(pr.min.x + 10.0 + 10.0, pr.center().y),
                    Vec2::splat(20.0),
                ),
                false,
            );
            let mut x = pr.min.x + 10.0 + 20.0 + 8.0;
            p.galley(
                Pos2::new(x, pr.center().y - name_g.size().y / 2.0),
                name_g,
                TEXT_SOFT,
            );
            x += p
                .layout_no_wrap("RustShot".to_owned(), font_semibold(12.5), TEXT_SOFT)
                .size()
                .x
                + 9.0;
            p.line_segment(
                [
                    Pos2::new(x, pr.center().y - 6.0),
                    Pos2::new(x, pr.center().y + 6.0),
                ],
                Stroke::new(1.0, BORDER),
            );
            x += 1.0 + 9.0;
            p.galley(
                Pos2::new(x, pr.center().y - label_g.size().y / 2.0),
                label_g,
                MUTED,
            );
        }

        // Bottom-right hint: image coordinate scale / dimensions
        {
            let text = format!("{} × {} source", self.img.width(), self.img.height());
            let pos = Pos2::new(screen.max.x - 18.0, screen.max.y - 18.0 - 15.0);
            Self::draw_chip(
                &p,
                pos,
                Align2::RIGHT_CENTER,
                &text,
                font_mono(10.5),
                TEXT_SOFT,
                Color32::from_rgba_unmultiplied(11, 16, 23, 200),
                Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                11.0,
                28.0,
            );
        }

        // Bottom-center aspect-ratio lock selector
        {
            let bar = aspect_layout.bar;
            p.rect_filled(
                bar,
                CornerRadius::same(15),
                Color32::from_rgba_unmultiplied(11, 16, 23, 214),
            );
            p.rect_stroke(
                bar,
                CornerRadius::same(15),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
                StrokeKind::Inside,
            );
            p.text(
                Pos2::new(bar.min.x + 13.0, bar.center().y),
                Align2::LEFT_CENTER,
                "ASPECT",
                font_mono(9.5),
                MUTED,
            );
            for (lock, chip) in &aspect_layout.chips {
                let selected = self.aspect == *lock;
                let hovered = hovered_aspect == Some(*lock);
                let (fill, border, fg) = if selected {
                    choice_colors(true, hovered)
                } else if hovered {
                    (alpha(Color32::WHITE, 12), alpha(Color32::WHITE, 45), TEXT)
                } else {
                    (Color32::TRANSPARENT, Color32::TRANSPARENT, MUTED)
                };
                if fill != Color32::TRANSPARENT {
                    p.rect_filled(*chip, CornerRadius::same(pill_radius(chip.height())), fill);
                }
                if border != Color32::TRANSPARENT {
                    p.rect_stroke(
                        *chip,
                        CornerRadius::same(pill_radius(chip.height())),
                        Stroke::new(1.0, border),
                        StrokeKind::Inside,
                    );
                }
                let g = p.layout_no_wrap(lock.label().to_owned(), font_semibold(11.5), fg);
                p.galley(
                    Pos2::new(
                        chip.center().x - g.size().x / 2.0,
                        chip.center().y - g.size().y / 2.0,
                    ),
                    g,
                    fg,
                );
            }
        }
    }
}

impl OverlayApp {
    fn draw_loupe(
        &self,
        p: &egui::Painter,
        tex: egui::TextureId,
        screen: Rect,
        pointer_screen: Pos2,
        pointer_img: Pos2,
        iw: f32,
        ih: f32,
    ) {
        const SPAN: i32 = 13;
        const ZOOM: f32 = 10.0;
        let side = SPAN as f32 * ZOOM; // 130
        let pad = 5.0;
        let header_h = 24.0;
        let footer_h = 24.0;
        let card_w = side + pad * 2.0; // 140
        let card_h = header_h + side + footer_h; // 178

        // Position beside the pointer, flipping when near an edge.
        let mut x = if pointer_screen.x + 28.0 + card_w <= screen.max.x - 14.0 {
            pointer_screen.x + 28.0
        } else {
            pointer_screen.x - 28.0 - card_w
        };
        let mut y = if pointer_screen.y + 28.0 + card_h <= screen.max.y - 14.0 {
            pointer_screen.y + 28.0
        } else {
            pointer_screen.y - 28.0 - card_h
        };
        x = x.clamp(
            screen.min.x + 14.0,
            (screen.max.x - card_w - 14.0).max(screen.min.x + 14.0),
        );
        y = y.clamp(
            screen.min.y + 14.0,
            (screen.max.y - card_h - 14.0).max(screen.min.y + 14.0),
        );
        let card = Rect::from_min_size(Pos2::new(x, y), Vec2::new(card_w, card_h));

        // Card shadow + fill
        for i in (1..=6).rev() {
            p.rect_filled(
                card.expand(i as f32 * 1.6).translate(Vec2::new(0.0, 4.0)),
                CornerRadius::same(14 + i as u8),
                Color32::from_rgba_unmultiplied(0, 0, 0, if i > 3 { 10 } else { 16 }),
            );
        }
        p.rect_filled(
            card,
            CornerRadius::same(12),
            Color32::from_rgba_unmultiplied(10, 15, 22, 248),
        );
        p.rect_stroke(
            card,
            CornerRadius::same(12),
            Stroke::new(1.0, alpha(CYAN, 150)),
            StrokeKind::Inside,
        );

        // Header
        p.text(
            Pos2::new(card.min.x + 10.0, card.min.y + header_h / 2.0),
            Align2::LEFT_CENTER,
            "PIXEL ZOOM",
            font_mono(9.5),
            MUTED,
        );
        p.text(
            Pos2::new(card.max.x - 10.0, card.min.y + header_h / 2.0),
            Align2::RIGHT_CENTER,
            "10×",
            font_mono(10.5),
            CYAN,
        );
        p.line_segment(
            [
                Pos2::new(card.min.x + 1.0, card.min.y + header_h),
                Pos2::new(card.max.x - 1.0, card.min.y + header_h),
            ],
            Stroke::new(1.0, alpha(BORDER, 180)),
        );

        // Image window centered on the pixel under the cursor.
        let img_w_i = self.img.width() as i32;
        let img_h_i = self.img.height() as i32;
        let span_x = SPAN.min(img_w_i).max(1) as f32;
        let span_y = SPAN.min(img_h_i).max(1) as f32;
        let px = (pointer_img.x.floor() as i32).clamp(0, img_w_i - 1);
        let py = (pointer_img.y.floor() as i32).clamp(0, img_h_i - 1);

        let ox = if img_w_i as f32 > span_x {
            ((px as f32 - (span_x - 1.0) * 0.5).round()).clamp(0.0, img_w_i as f32 - span_x)
        } else {
            0.0
        };
        let oy = if img_h_i as f32 > span_y {
            ((py as f32 - (span_y - 1.0) * 0.5).round()).clamp(0.0, img_h_i as f32 - span_y)
        } else {
            0.0
        };

        let inner = Rect::from_min_size(
            Pos2::new(card.min.x + pad, card.min.y + header_h + 2.0),
            Vec2::new(side, side),
        );
        let uv = Rect::from_min_max(
            Pos2::new(ox / iw, oy / ih),
            Pos2::new(((ox + span_x) / iw).min(1.0), ((oy + span_y) / ih).min(1.0)),
        );

        // Backdrop in case the texture has transparent edges
        p.rect_filled(inner, CornerRadius::ZERO, Color32::from_rgb(6, 9, 13));
        let clipped = p.with_clip_rect(inner.intersect(screen));
        clipped.image(tex, inner, uv, Color32::WHITE);

        // Pixel grid
        let cell_w = inner.width() / span_x;
        let cell_h = inner.height() / span_y;
        for i in 0..=span_x as i32 {
            let gx = inner.min.x + i as f32 * cell_w;
            clipped.line_segment(
                [Pos2::new(gx, inner.min.y), Pos2::new(gx, inner.max.y)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 44)),
            );
        }
        for j in 0..=span_y as i32 {
            let gy = inner.min.y + j as f32 * cell_h;
            clipped.line_segment(
                [Pos2::new(inner.min.x, gy), Pos2::new(inner.max.x, gy)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 44)),
            );
        }

        // Highlight the exact pixel under the pointer
        let cell_x = inner.min.x + (px as f32 - ox) * cell_w;
        let cell_y = inner.min.y + (py as f32 - oy) * cell_h;
        let cell = Rect::from_min_size(Pos2::new(cell_x, cell_y), Vec2::new(cell_w, cell_h));
        let cell_center = cell.center();
        // center guide lines through the highlighted pixel
        clipped.line_segment(
            [
                Pos2::new(inner.min.x, cell_center.y),
                Pos2::new(inner.max.x, cell_center.y),
            ],
            Stroke::new(1.0, alpha(ACCENT_HOT, 120)),
        );
        clipped.line_segment(
            [
                Pos2::new(cell_center.x, inner.min.y),
                Pos2::new(cell_center.x, inner.max.y),
            ],
            Stroke::new(1.0, alpha(ACCENT_HOT, 120)),
        );
        clipped.rect_filled(cell, CornerRadius::ZERO, alpha(Color32::WHITE, 20));
        clipped.rect_stroke(
            cell,
            CornerRadius::ZERO,
            Stroke::new(3.0, Color32::from_rgba_unmultiplied(0, 0, 0, 150)),
            StrokeKind::Middle,
        );
        clipped.rect_stroke(
            cell,
            CornerRadius::ZERO,
            Stroke::new(1.6, CYAN),
            StrokeKind::Middle,
        );
        clipped.circle_filled(cell_center, 2.0, Color32::WHITE);

        // thin inner frame
        p.rect_stroke(
            inner,
            CornerRadius::ZERO,
            Stroke::new(1.0, alpha(BORDER, 200)),
            StrokeKind::Inside,
        );

        // Footer coordinates
        let foot_y = inner.max.y + footer_h / 2.0 + 1.0;
        let dot = Rect::from_center_size(Pos2::new(card.min.x + 12.0, foot_y), Vec2::splat(6.0));
        p.rect_filled(dot, CornerRadius::same(2), CYAN);
        p.text(
            Pos2::new(card.min.x + 22.0, foot_y),
            Align2::LEFT_CENTER,
            format!("x {px:>4}   y {py:>4}"),
            font_mono(11.0),
            TEXT_SOFT,
        );
        p.text(
            Pos2::new(card.max.x - 10.0, foot_y),
            Align2::RIGHT_CENTER,
            "PX",
            font_mono(9.0),
            MUTED,
        );
    }
}

pub fn run(opts: OverlayOptions) -> Result<i32, String> {
    if std::env::var("RUSTSHOT_FAIL_WINDOW").ok().as_deref() == Some("overlay") {
        return Err(
            "Could not open the region selection window: forced window-start failure.".to_owned(),
        );
    }
    let img = image::open(&opts.screenshot)
        .map_err(|e| format!("Could not open the captured screenshot: {e}"))?
        .to_rgba8();
    let iw = img.width();
    let ih = img.height();
    if iw == 0 || ih == 0 {
        return Err("The captured screenshot is empty.".to_owned());
    }

    let initial_selection = opts.auto_rect.map(|(x, y, w, h)| {
        clamp_image_rect(
            [x as f32, y as f32, (x + w) as f32, (y + h) as f32],
            iw as f32,
            ih as f32,
        )
    });
    let auto_pointer = initial_selection
        .map(|s| Pos2::new(s[0] + (s[2] - s[0]) * 0.62, s[1] + (s[3] - s[1]) * 0.44));

    let code: Arc<Mutex<Option<i32>>> = Arc::new(Mutex::new(None));
    let app_code = code.clone();
    let auto_mode = initial_selection.is_some();
    let auto_hold = Duration::from_millis(opts.auto_hold_ms.max(100));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RustShot — Select Region")
            .with_app_id("rustshot-overlay")
            .with_fullscreen(true)
            .with_decorations(false)
            .with_resizable(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop)
            .with_taskbar(false)
            .with_icon(theme::app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "RustShot",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            let color_image =
                egui::ColorImage::from_rgba_unmultiplied([iw as usize, ih as usize], img.as_raw());
            let tex = cc.egui_ctx.load_texture(
                "rustshot-frozen-screen",
                color_image,
                TextureOptions::NEAREST,
            );
            Ok(Box::new(OverlayApp {
                img,
                tex,
                result_path: opts.result,
                code: app_code,
                selection: initial_selection,
                drag_start: None,
                dragging: false,
                aspect: AspectLock::Free,
                auto_mode,
                auto_start: Instant::now(),
                auto_hold,
                auto_done: false,
                auto_pointer,
                last_pointer: None,
                raw_pointer: None,
                key_cursor: None,
                key_anchor: None,
                key_corner_set: false,
                cursor_hidden: false,
                error: None,
            }))
        }),
    )
    .map_err(|e| format!("Could not open the region selection window: {e}"))?;

    let result = code.lock().ok().and_then(|c| *c).unwrap_or(1);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_nudge_moves_and_clamps_the_reticle() {
        let moved = nudge_reticle(Pos2::new(10.0, 10.0), 1.0, -1.0, 100.0, 80.0);
        assert_eq!(moved, Pos2::new(11.0, 9.0));
        let clamped = nudge_reticle(Pos2::new(0.0, 80.0), -4.0, 4.0, 100.0, 80.0);
        assert_eq!(clamped, Pos2::new(0.0, 80.0));
    }

    #[test]
    fn keyboard_corners_make_a_confirmable_region() {
        let sel = selection_between(
            Pos2::new(20.0, 30.0),
            Pos2::new(60.0, 70.0),
            false,
            AspectLock::Free,
            200.0,
            120.0,
        );
        assert_eq!(sel, [20.0, 30.0, 60.0, 70.0]);
        assert!(selection_ready(sel));
        assert!(!selection_ready([20.0, 30.0, 21.0, 31.0]));
    }
}
