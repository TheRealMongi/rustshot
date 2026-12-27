//! Mode picker: the first window shown after pressing PrintScreen.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::resolution::Resolution;
use crate::theme;
use crate::theme::*;
use crate::widgets::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Full,
    Region,
    Window,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Full => "full",
            Mode::Region => "region",
            Mode::Window => "window",
        }
    }
}

pub struct LauncherApp {
    result: Arc<Mutex<Option<(Mode, Resolution)>>>,
    focus: Option<usize>,
    resolution: Resolution,
    show_help: bool,
}

/// Short help shown on the picker and the preview.
pub(crate) fn draw_help_panel(p: &egui::Painter, screen: Rect) {
    p.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(4, 7, 12, 196));
    let panel_w = 536.0_f32.min(screen.width() - 48.0);
    let panel_h = 560.0_f32.min(screen.height() - 40.0);
    let panel = Rect::from_center_size(screen.center(), Vec2::new(panel_w, panel_h));
    card(p, panel, 16, CARD, BORDER);

    let left = panel.min.x + 22.0;
    let right = panel.max.x - 22.0;
    let mut y = panel.min.y + 18.0;

    p.text(
        Pos2::new(left, y),
        Align2::LEFT_TOP,
        "How to use RustShot",
        font_bold(20.0),
        TEXT,
    );
    let close_y = y + 10.0;
    let esc_w = help_keycap_width(p, "Esc");
    let h_w = help_keycap_width(p, "H");
    let close_x = right - esc_w;
    help_keycap(p, close_x, close_y, "Esc");
    p.text(
        Pos2::new(close_x - 6.0, close_y),
        Align2::RIGHT_CENTER,
        "or",
        font_regular(11.5),
        MUTED,
    );
    help_keycap(p, close_x - 6.0 - 16.0 - h_w, close_y, "H");
    y += 28.0;
    p.text(
        Pos2::new(left, y),
        Align2::LEFT_TOP,
        "Capture, mark the shot, then save or copy.",
        font_regular(13.0),
        TEXT_SOFT,
    );
    y += 22.0;
    divider(p, left, right, y, alpha(BORDER_SOFT, 160));
    y += 14.0;

    y = help_section(p, left, y, "CAPTURE");
    y = help_pair(
        p,
        left,
        right,
        y,
        ("1", "Full screen"),
        ("2", "Select a region"),
    );
    y = help_pair(
        p,
        left,
        right,
        y,
        ("3", "Select a window"),
        ("R", "Cycle output size"),
    );
    y = help_line(p, left, y, "Esc", "Cancel");
    y += 6.0;

    y = help_section(p, left, y, "REGION");
    y = help_body(
        p,
        left,
        y,
        "Drag the reticle, or move it with the arrow keys.",
    );
    y = help_pair(
        p,
        left,
        right,
        y,
        ("Space", "Set each corner"),
        ("Enter", "Confirm"),
    );
    y = help_line(p, left, y, "Esc", "Cancel, or right-click");
    y += 6.0;

    y = help_section(p, left, y, "WINDOW");
    y = help_body(
        p,
        left,
        y,
        "Click a window thumbnail, even if it is covered.",
    );
    y = help_pair(
        p,
        left,
        right,
        y,
        ("Enter", "Capture the selected window"),
        ("Esc", "Cancel"),
    );
    y += 6.0;

    y = help_section(p, left, y, "PREVIEW");
    y = help_pair(
        p,
        left,
        right,
        y,
        ("Ctrl+S", "Save PNG"),
        ("Ctrl+C", "Copy"),
    );
    y = help_line(p, left, y, "Ctrl+N", "New capture");
    y = help_body(
        p,
        left,
        y,
        "Circle offers Freehand, Ellipse, Outline, and Fill.",
    );
    y = help_body(
        p,
        left,
        y,
        "Box offers Freehand, Square, Outline, and Fill.",
    );
    y = help_body(
        p,
        left,
        y,
        "Click a highlight to recolour, move, or resize it.",
    );
    y = help_pair(
        p,
        left,
        right,
        y,
        ("Shift", "Lock a circle or square"),
        ("Ctrl+Z", "Undo a mark"),
    );
    y += 8.0;
    divider(p, left, right, y, alpha(BORDER_SOFT, 160));
    y += 12.0;
    let _ = help_body(
        p,
        left,
        y,
        "If capture fails, nothing is saved. Choose Try again.",
    );
}

fn help_section(p: &egui::Painter, x: f32, y: f32, label: &str) -> f32 {
    p.text(
        Pos2::new(x, y),
        Align2::LEFT_TOP,
        label,
        font_mono(9.0),
        MUTED,
    );
    y + 18.0
}

fn help_body(p: &egui::Painter, x: f32, y: f32, text: &str) -> f32 {
    p.text(
        Pos2::new(x, y),
        Align2::LEFT_TOP,
        text,
        font_regular(13.0),
        TEXT_SOFT,
    );
    y + 20.0
}

fn help_keycap_width(p: &egui::Painter, label: &str) -> f32 {
    let galley = p.layout_no_wrap(label.to_owned(), font_mono(10.5), TEXT);
    (galley.size().x + 12.0).max(22.0)
}

fn help_keycap(p: &egui::Painter, x: f32, cy: f32, label: &str) -> f32 {
    let galley = p.layout_no_wrap(label.to_owned(), font_mono(10.5), TEXT);
    let w = (galley.size().x + 12.0).max(22.0);
    let h = 20.0;
    let rect = Rect::from_min_size(Pos2::new(x, cy - h / 2.0), Vec2::new(w, h));
    p.rect_filled(rect, CornerRadius::same(5), BG0);
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );
    p.galley(
        Pos2::new(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        TEXT,
    );
    w
}

fn help_line(p: &egui::Painter, x: f32, y: f32, key: &str, text: &str) -> f32 {
    let cy = y + 10.0;
    let key_w = help_keycap(p, x, cy, key);
    p.text(
        Pos2::new(x + key_w + 8.0, cy),
        Align2::LEFT_CENTER,
        text,
        font_regular(13.0),
        TEXT_SOFT,
    );
    y + 26.0
}

fn help_pair(
    p: &egui::Painter,
    left: f32,
    right: f32,
    y: f32,
    first: (&str, &str),
    second: (&str, &str),
) -> f32 {
    let mid = left + (right - left) * 0.50;
    help_line(p, left, y, first.0, first.1);
    help_line(p, mid, y, second.0, second.1);
    y + 26.0
}

impl LauncherApp {
    fn choose(&mut self, mode: Mode, ctx: &egui::Context) {
        if let Ok(mut r) = self.result.lock() {
            *r = Some((mode, self.resolution));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn draw_card(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        idx: usize,
        mode: Mode,
        title: &str,
        desc: &str,
        tag: &str,
        icon_kind: Icon,
        accent: Color32,
        keycap_label: &str,
        ctx: &egui::Context,
    ) {
        let id = ui.scope_id().with(("launcher_card", idx));
        let resp = ui.interact(rect, id, Sense::click());
        if resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
            self.focus = Some(idx);
        }
        let hovered = resp.hovered() || self.focus == Some(idx);
        let pressed = resp.is_pointer_button_down_on();

        let lift = if hovered && !theme::reduced_motion() {
            -2.0
        } else {
            0.0
        };
        let r = rect.translate(Vec2::new(0.0, if pressed { 1.0 } else { lift }));

        let p = ui.painter_at(rect.expand(14.0));

        // Shadow
        for i in (1..=6).rev() {
            let grow = i as f32 * 1.5;
            p.rect_filled(
                r.expand(grow).translate(Vec2::new(0.0, 4.0)),
                CornerRadius::same(20 + i as u8),
                Color32::from_rgba_unmultiplied(0, 0, 0, if hovered { 12 } else { 8 }),
            );
        }
        // Card body
        let fill = if hovered { CARD_HOVER } else { CARD };
        p.rect_filled(r, CornerRadius::same(18), fill);
        if hovered {
            // faint accent wash at top
            let top = Rect::from_min_size(r.min, Vec2::new(r.width(), 90.0));
            // draw stacked translucent strips to fake a gradient
            for i in 0..18 {
                let t = i as f32 / 18.0;
                let a = ((1.0 - t).powf(1.6) * 18.0) as u8;
                let strip = Rect::from_min_size(
                    Pos2::new(top.min.x + 1.0, top.min.y + t * top.height()),
                    Vec2::new(top.width() - 2.0, top.height() / 18.0 + 0.5),
                );
                p.rect_filled(strip, CornerRadius::same(0), alpha(accent, a));
            }
        }
        p.rect_stroke(
            r,
            CornerRadius::same(18),
            Stroke::new(
                if hovered { 1.6 } else { 1.0 },
                if hovered { accent } else { BORDER },
            ),
            StrokeKind::Inside,
        );
        // Inner top highlight
        p.rect_filled(
            Rect::from_min_size(
                r.min + Vec2::new(18.0, 1.0),
                Vec2::new(r.width() - 36.0, 1.0),
            ),
            CornerRadius::ZERO,
            alpha(Color32::WHITE, if hovered { 22 } else { 10 }),
        );

        let x0 = r.min.x + 22.0;
        let y0 = r.min.y + 22.0;

        // Icon tile
        let tile = Rect::from_min_size(Pos2::new(x0, y0), Vec2::splat(48.0));
        if hovered {
            for i in 1..=3 {
                p.rect_filled(
                    tile.expand(i as f32 * 2.0),
                    CornerRadius::same(13 + i as u8),
                    alpha(accent, 10 - i as u8 * 2),
                );
            }
            p.rect_filled(tile, CornerRadius::same(13), accent);
            icon(&p, icon_kind, tile.shrink(12.0), ACCENT_TEXT, 2.0);
        } else {
            p.rect_filled(tile, CornerRadius::same(13), alpha(accent, 26));
            p.rect_stroke(
                tile,
                CornerRadius::same(13),
                Stroke::new(1.0, alpha(accent, 70)),
                StrokeKind::Inside,
            );
            icon(&p, icon_kind, tile.shrink(12.0), accent, 1.9);
        }

        // Numbered keycap top-right
        let kc_text = keycap_label;
        let kc_font = font_mono(12.0);
        let kg = p.layout_no_wrap(
            kc_text.to_owned(),
            kc_font,
            if hovered { accent } else { MUTED },
        );
        let kw = kg.size().x + 16.0;
        let kr = Rect::from_min_size(
            Pos2::new(r.max.x - 18.0 - kw, r.min.y + 20.0),
            Vec2::new(kw, 26.0),
        );
        p.rect_filled(
            kr,
            CornerRadius::same(7),
            if hovered { alpha(accent, 22) } else { BG2 },
        );
        p.rect_stroke(
            kr,
            CornerRadius::same(7),
            Stroke::new(1.0, if hovered { alpha(accent, 130) } else { BORDER }),
            StrokeKind::Inside,
        );
        p.galley(
            Pos2::new(
                kr.center().x - kg.size().x / 2.0,
                kr.center().y - kg.size().y / 2.0,
            ),
            kg,
            if hovered { accent } else { MUTED },
        );

        // Title
        p.text(
            Pos2::new(x0, r.min.y + 78.0),
            Align2::LEFT_TOP,
            title,
            font_bold(20.0),
            TEXT,
        );

        // Description (wrapped)
        let desc_galley = p.layout(desc.to_owned(), font_regular(12.5), MUTED, r.width() - 44.0);
        p.galley(Pos2::new(x0, r.min.y + 110.0), desc_galley, MUTED);

        // Footer row — keep clear breathing room between the divider, the
        // footer label, and the arrow disc.
        let footer_y = r.max.y - 31.0;
        divider(&p, x0, r.max.x - 22.0, footer_y - 22.0, alpha(BORDER, 140));
        p.text(
            Pos2::new(x0, footer_y),
            Align2::LEFT_CENTER,
            tag,
            font_medium(12.5),
            if hovered { accent } else { MUTED },
        );
        // Arrow disc
        let disc = Rect::from_center_size(Pos2::new(r.max.x - 34.0, footer_y), Vec2::splat(26.0));
        if hovered {
            p.circle_filled(disc.center(), 13.0, alpha(accent, 28));
            icon(&p, Icon::ArrowRight, disc.shrink(6.0), accent, 1.8);
        } else {
            p.circle_stroke(disc.center(), 12.5, Stroke::new(1.0, BORDER));
            icon(&p, Icon::ArrowRight, disc.shrink(7.0), FAINT, 1.6);
        }

        if resp.clicked() {
            self.choose(mode, ctx);
        }
    }

    fn draw_resolution_row(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        ctx: &egui::Context,
    ) {
        p.rect_filled(rect, CornerRadius::same(14), CARD);
        p.rect_stroke(
            rect,
            CornerRadius::same(14),
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );

        let x0 = rect.min.x + 18.0;
        p.text(
            Pos2::new(x0, rect.min.y + 10.0),
            Align2::LEFT_TOP,
            "OUTPUT RESOLUTION",
            font_mono(9.0),
            MUTED,
        );
        p.text(
            Pos2::new(x0, rect.min.y + 27.0),
            Align2::LEFT_TOP,
            self.resolution.detail(),
            font_regular(12.5),
            TEXT_SOFT,
        );

        let chip_h = 32.0;
        let gap = 8.0;
        let chip_w = |r: Resolution| if r == Resolution::HighRes { 88.0 } else { 68.0 };
        let total: f32 = Resolution::ALL.iter().map(|r| chip_w(*r)).sum::<f32>()
            + gap * (Resolution::ALL.len() as f32 - 1.0);
        let mut x = rect.max.x - 12.0 - total;
        let cy = rect.center().y;

        for res in Resolution::ALL {
            let w = chip_w(res);
            let chip = Rect::from_min_size(Pos2::new(x, cy - chip_h / 2.0), Vec2::new(w, chip_h));
            let id = ui.scope_id().with(("resolution_option", res.as_str()));
            let resp = ui.interact(chip, id, Sense::click());
            let selected = self.resolution == res;
            let hovered = resp.hovered();
            if hovered {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let (fill, border, text_color) = if selected {
                (alpha(ACCENT, 28), alpha(ACCENT, 210), ACCENT_HOT)
            } else if hovered {
                (BG3, alpha(ACCENT, 120), TEXT)
            } else {
                (BG2, BORDER_SOFT, MUTED)
            };
            p.rect_filled(chip, CornerRadius::same(9), fill);
            p.rect_stroke(
                chip,
                CornerRadius::same(9),
                Stroke::new(if selected { 1.3 } else { 1.0 }, border),
                StrokeKind::Inside,
            );
            let g = p.layout_no_wrap(res.label().to_owned(), font_semibold(12.0), text_color);
            p.galley(
                Pos2::new(
                    chip.center().x - g.size().x / 2.0,
                    chip.center().y - g.size().y / 2.0,
                ),
                g,
                text_color,
            );
            if resp.clicked() {
                self.resolution = res;
                ctx.request_repaint();
            }
            x += w + gap;
        }
    }

    fn draw_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect().expand(2.0);
        let p = ui.painter_at(rect);

        // Background
        vertical_gradient(
            &p,
            rect,
            Color32::from_rgb(13, 19, 27),
            Color32::from_rgb(8, 12, 17),
        );
        radial_glow(
            &p,
            Pos2::new(rect.max.x - 40.0, rect.min.y + 20.0),
            360.0,
            ACCENT,
            12,
        );
        radial_glow(
            &p,
            Pos2::new(rect.min.x + 60.0, rect.max.y - 20.0),
            300.0,
            CYAN,
            10,
        );

        // Faint dot grid for texture
        let step = 30.0;
        let mut gy = rect.min.y + 14.0;
        while gy < rect.max.y {
            let mut gx = rect.min.x + 14.0;
            while gx < rect.max.x {
                let dx = (gx - (rect.max.x - 40.0)) / 380.0;
                let dy = (gy - (rect.min.y + 10.0)) / 330.0;
                let f = (1.0 - (dx * dx + dy * dy)).clamp(0.0, 1.0);
                if f > 0.05 {
                    p.circle_filled(
                        Pos2::new(gx, gy),
                        1.1,
                        alpha(Color32::from_rgb(120, 140, 165), (f * 26.0) as u8),
                    );
                }
                gx += step;
            }
            gy += step;
        }

        let width = rect.width();
        let pad = 32.0;
        let left = rect.min.x + pad;
        let right = rect.max.x - pad;
        let top = rect.min.y;

        // ── Header ───────────────────────────────────────────────────────────
        let mark_rect = Rect::from_min_size(Pos2::new(left, top + 26.0), Vec2::splat(38.0));
        brand_mark(&p, mark_rect, true);
        p.text(
            Pos2::new(left + 50.0, top + 27.0),
            Align2::LEFT_TOP,
            "RustShot",
            font_bold(21.0),
            TEXT,
        );
        p.text(
            Pos2::new(left + 51.0, top + 52.0),
            Align2::LEFT_TOP,
            "LOCAL SCREENSHOT STUDIO",
            font_mono(9.5),
            MUTED,
        );

        // Right: PrintScreen hint
        let kc = Rect::from_min_size(Pos2::new(right - 132.0, top + 33.0), Vec2::new(132.0, 28.0));
        p.rect_filled(kc, CornerRadius::same(8), BG2);
        p.rect_stroke(
            kc,
            CornerRadius::same(8),
            Stroke::new(1.0, BORDER),
            StrokeKind::Inside,
        );
        icon(
            &p,
            Icon::Keyboard,
            Rect::from_center_size(Pos2::new(kc.min.x + 19.0, kc.center().y), Vec2::splat(15.0)),
            MUTED,
            1.5,
        );
        p.text(
            Pos2::new(kc.min.x + 33.0, kc.center().y),
            Align2::LEFT_CENTER,
            "PrintScreen",
            font_mono(11.5),
            TEXT_SOFT,
        );

        // ── Heading ──────────────────────────────────────────────────────────
        p.text(
            Pos2::new(left, top + 86.0),
            Align2::LEFT_TOP,
            "What are we capturing?",
            font_bold(26.0),
            TEXT,
        );
        p.text(
            Pos2::new(left + 1.0, top + 121.0),
            Align2::LEFT_TOP,
            "Pick a mode first — you'll preview the result before anything is saved.",
            font_regular(13.5),
            MUTED,
        );

        // ── Cards ────────────────────────────────────────────────────────────
        let gap = 16.0;
        let card_w = (width - pad * 2.0 - gap * 2.0) / 3.0;
        let card_h = 216.0;
        let card_y = top + 154.0;
        let r_full = Rect::from_min_size(Pos2::new(left, card_y), Vec2::new(card_w, card_h));
        let r_region = Rect::from_min_size(
            Pos2::new(left + card_w + gap, card_y),
            Vec2::new(card_w, card_h),
        );
        let r_window = Rect::from_min_size(
            Pos2::new(left + (card_w + gap) * 2.0, card_y),
            Vec2::new(card_w, card_h),
        );

        self.draw_card(
            ui,
            r_full,
            0,
            Mode::Full,
            "Full Screen",
            "Capture everything on your desktop in one clean frame.",
            "Entire desktop",
            Icon::Monitor,
            ACCENT,
            "1",
            &ctx,
        );
        self.draw_card(
            ui,
            r_region,
            1,
            Mode::Region,
            "Select Region",
            "Drag a crosshair reticle and crop with pixel-level precision.",
            "Precision crop",
            Icon::Crosshair,
            CYAN,
            "2",
            &ctx,
        );
        self.draw_card(
            ui,
            r_window,
            2,
            Mode::Window,
            "Select Window",
            "Capture one open window, even if another window is covering it.",
            "One window",
            Icon::Window,
            SUCCESS,
            "3",
            &ctx,
        );

        // ── Output resolution selector ───────────────────────────────────────
        let res_rect =
            Rect::from_min_size(Pos2::new(left, top + 384.0), Vec2::new(right - left, 58.0));
        self.draw_resolution_row(ui, &p, res_rect, &ctx);

        // ── Footer ───────────────────────────────────────────────────────────
        let foot_line_y = top + 532.0;
        divider(&p, left, right, foot_line_y, alpha(BORDER, 130));
        let foot_y = top + 560.0;

        // Left: local-only badge
        let lock_rect = Rect::from_center_size(Pos2::new(left + 7.0, foot_y), Vec2::splat(15.0));
        icon(&p, Icon::Lock, lock_rect, CYAN, 1.5);
        p.text(
            Pos2::new(left + 20.0, foot_y),
            Align2::LEFT_CENTER,
            "100% local — nothing leaves this machine",
            font_medium(12.5),
            TEXT_SOFT,
        );

        // Right: escape hint
        let esc_w = 52.0;
        let esc_rect = Rect::from_min_size(
            Pos2::new(right - esc_w, foot_y - 12.0),
            Vec2::new(esc_w, 24.0),
        );
        p.rect_filled(esc_rect, CornerRadius::same(6), BG2);
        p.rect_stroke(
            esc_rect,
            CornerRadius::same(6),
            Stroke::new(1.0, BORDER),
            StrokeKind::Inside,
        );
        p.text(
            esc_rect.center(),
            Align2::CENTER_CENTER,
            "Esc",
            font_mono(11.0),
            MUTED,
        );
        p.text(
            Pos2::new(esc_rect.min.x - 8.0, foot_y),
            Align2::RIGHT_CENTER,
            "cancel",
            font_regular(12.0),
            MUTED,
        );

        // Subtle hint above footer
        let hint = "1 / 2 / 3  pick   ·   H  help   ·   steps in README.md   ·   R  resolution";
        p.text(
            Pos2::new(left + 1.0, top + 464.0),
            Align2::LEFT_CENTER,
            hint,
            font_regular(11.0),
            MUTED,
        );

        if self.show_help {
            let _ = ui.interact(
                rect,
                ui.scope_id().with("launcher_help_shield"),
                Sense::click(),
            );
            draw_help_panel(&p, rect);
        }

        // ── Keyboard ─────────────────────────────────────────────────────────
        let (esc, enter, one, two, three, left_key, right_key, tab, space, cycle_res, help) = ctx
            .input(|i| {
                (
                    i.key_pressed(Key::Escape),
                    i.key_pressed(Key::Enter),
                    i.key_pressed(Key::Num1),
                    i.key_pressed(Key::Num2),
                    i.key_pressed(Key::Num3),
                    i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowRight),
                    i.key_pressed(Key::Tab),
                    i.key_pressed(Key::Space),
                    i.key_pressed(Key::R),
                    i.key_pressed(Key::H),
                )
            });

        if help {
            self.show_help = !self.show_help;
            ctx.request_repaint();
            return;
        }
        if esc {
            if self.show_help {
                self.show_help = false;
                ctx.request_repaint();
                return;
            }
            // Leave result as None (cancel).
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.show_help {
            return;
        }
        if cycle_res {
            self.resolution = self.resolution.next();
            ctx.request_repaint();
        }
        if one {
            self.choose(Mode::Full, &ctx);
            return;
        }
        if two {
            self.choose(Mode::Region, &ctx);
            return;
        }
        if three {
            self.choose(Mode::Window, &ctx);
            return;
        }
        if left_key {
            self.focus = Some(match self.focus {
                Some(0) | None => 0,
                Some(n) => n.saturating_sub(1),
            });
        }
        if right_key {
            self.focus = Some(match self.focus {
                Some(2) => 2,
                Some(n) => n + 1,
                None => 0,
            });
        }
        if tab {
            self.focus = match self.focus {
                Some(0) => Some(1),
                Some(1) => Some(2),
                _ => Some(0),
            };
        }
        if enter || space {
            match self.focus {
                Some(1) => self.choose(Mode::Region, &ctx),
                Some(2) => self.choose(Mode::Window, &ctx),
                Some(0) => self.choose(Mode::Full, &ctx),
                _ => self.choose(Mode::Full, &ctx),
            }
        }
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG0))
            .show(ui, |ui| {
                self.draw_ui(ui);
            });
    }
}

/// Launch the mode picker.
/// `Ok(Some(...))` is a choice, `Ok(None)` is a real cancel, and `Err` means the window failed to start.
pub fn run() -> Result<Option<(Mode, Resolution)>, String> {
    if std::env::var("RUSTSHOT_FAIL_WINDOW").ok().as_deref() == Some("launcher") {
        return Err("Could not open the picker window: forced window-start failure.".to_owned());
    }
    let result: Arc<Mutex<Option<(Mode, Resolution)>>> = Arc::new(Mutex::new(None));
    let app_result = result.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RustShot")
            .with_app_id("rustshot")
            .with_inner_size([980.0, 600.0])
            .with_min_inner_size([980.0, 600.0])
            .with_max_inner_size([980.0, 600.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(theme::app_icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "RustShot",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(LauncherApp {
                result: app_result,
                focus: None,
                resolution: Resolution::HighRes,
                show_help: false,
            }))
        }),
    )
    .map_err(|e| format!("Could not open the picker window: {e}"))?;
    Ok(result.lock().ok().and_then(|r| *r))
}

/// Convenience for the supervisor: write the selected mode + resolution to a file.
pub fn write_choice(path: &PathBuf, mode: Mode, resolution: Resolution) -> std::io::Result<()> {
    std::fs::write(
        path,
        format!("{}\n{}\n", mode.as_str(), resolution.as_str()),
    )
}
