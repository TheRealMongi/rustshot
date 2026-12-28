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
    let panel_h = 660.0_f32.min(screen.height() - 40.0);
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
    y = help_line(p, left, y, "Esc", "Close, or keep editing if asked");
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
    y = help_body(
        p,
        left,
        y,
        "Text places captions on the screenshot or padding.",
    );
    y = help_body(
        p,
        left,
        y,
        "Open Text for fonts, plate colour, and plate opacity.",
    );
    y = help_body(
        p,
        left,
        y,
        "Drag a caption to move it, or drag a handle to resize it.",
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

fn paint_mode_preview(p: &egui::Painter, rect: Rect, mode: Mode, selected: bool) {
    p.rect_filled(rect, CornerRadius::same(12), BG0);
    p.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );
    match mode {
        Mode::Full => {
            let inner = rect.shrink(10.0);
            vertical_gradient(
                p,
                inner,
                Color32::from_rgb(36, 42, 52),
                Color32::from_rgb(18, 22, 28),
            );
            p.rect_stroke(
                inner.shrink(8.0),
                CornerRadius::same(8),
                Stroke::new(1.0, if selected { ACCENT } else { BORDER }),
                StrokeKind::Inside,
            );
            p.text(
                Pos2::new(inner.max.x - 8.0, inner.max.y - 8.0),
                Align2::RIGHT_BOTTOM,
                "2560×1440",
                font_mono(11.0),
                TEXT,
            );
        }
        Mode::Region => {
            let inner = rect.shrink(18.0);
            p.rect_filled(inner, CornerRadius::same(6), alpha(CYAN, 28));
            p.rect_stroke(
                inner,
                CornerRadius::same(6),
                Stroke::new(1.6, CYAN),
                StrokeKind::Inside,
            );
            p.text(
                inner.center(),
                Align2::CENTER_CENTER,
                "940×580",
                font_mono(11.0),
                TEXT,
            );
        }
        Mode::Window => {
            let gap = 8.0;
            let cell_w = (rect.width() - 24.0 - gap) / 2.0;
            let cell_h = (rect.height() - 24.0 - gap) / 2.0;
            for row in 0..2 {
                for col in 0..2 {
                    let cell = Rect::from_min_size(
                        Pos2::new(
                            rect.min.x + 12.0 + col as f32 * (cell_w + gap),
                            rect.min.y + 12.0 + row as f32 * (cell_h + gap),
                        ),
                        Vec2::new(cell_w, cell_h),
                    );
                    let active = row == 0 && col == 0;
                    p.rect_filled(cell, CornerRadius::same(6), if active { BG3 } else { CARD });
                    p.rect_stroke(
                        cell,
                        CornerRadius::same(6),
                        Stroke::new(1.0, if active { CYAN } else { BORDER }),
                        StrokeKind::Inside,
                    );
                    p.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(cell.min.x + 8.0, cell.min.y + 8.0),
                            Vec2::new(cell_w * 0.42, 4.0),
                        ),
                        CornerRadius::same(2),
                        if active { CYAN } else { FAINT },
                    );
                }
            }
        }
    }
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
        icon_kind: Icon,
        keycap_label: &str,
        ctx: &egui::Context,
    ) {
        let id = ui.scope_id().with(("launcher_card", idx));
        let resp = ui.interact(rect, id, Sense::click());
        if resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
            self.focus = Some(idx);
        }
        let selected = self.focus.unwrap_or(0) == idx;
        let hovered = resp.hovered() || selected;
        let pressed = resp.is_pointer_button_down_on();
        let r = rect.translate(Vec2::new(0.0, if pressed { 1.0 } else { 0.0 }));
        let p = ui.painter_at(rect.expand(8.0));

        let fill = if selected {
            BG3
        } else if hovered {
            CARD_HOVER
        } else {
            CARD
        };
        p.rect_filled(r, CornerRadius::same(16), fill);
        p.rect_stroke(
            r,
            CornerRadius::same(16),
            Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected { ACCENT } else { BORDER },
            ),
            StrokeKind::Inside,
        );

        let x0 = r.min.x + 16.0;
        let y0 = r.min.y + 16.0;
        icon(
            &p,
            icon_kind,
            Rect::from_min_size(Pos2::new(x0, y0), Vec2::splat(18.0)),
            if selected { ACCENT } else { MUTED },
            1.7,
        );
        p.text(
            Pos2::new(x0 + 26.0, y0 + 9.0),
            Align2::LEFT_CENTER,
            title,
            font_semibold(15.0),
            TEXT,
        );

        let kc_font = font_mono(12.0);
        let kg = p.layout_no_wrap(
            keycap_label.to_owned(),
            kc_font,
            if selected { ACCENT_TEXT } else { MUTED },
        );
        let kw = (kg.size().x + 14.0).max(24.0);
        let kr = Rect::from_min_size(
            Pos2::new(r.max.x - 16.0 - kw, y0 - 2.0),
            Vec2::new(kw, 22.0),
        );
        p.rect_filled(
            kr,
            CornerRadius::same(6),
            if selected { ACCENT } else { BG3 },
        );
        p.galley(
            Pos2::new(
                kr.center().x - kg.size().x / 2.0,
                kr.center().y - kg.size().y / 2.0,
            ),
            kg,
            if selected { ACCENT_TEXT } else { MUTED },
        );

        let preview = Rect::from_min_max(
            Pos2::new(r.min.x + 16.0, r.min.y + 50.0),
            Pos2::new(r.max.x - 16.0, r.max.y - 62.0),
        );
        paint_mode_preview(&p, preview, mode, selected);

        let desc_galley = p.layout(desc.to_owned(), font_regular(12.0), MUTED, r.width() - 32.0);
        p.galley(Pos2::new(x0, r.max.y - 50.0), desc_galley, MUTED);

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
        p.rect_filled(rect, CornerRadius::same(16), CARD);
        p.rect_stroke(
            rect,
            CornerRadius::same(16),
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );

        let x0 = rect.min.x + 18.0;
        p.text(
            Pos2::new(x0, rect.center().y),
            Align2::LEFT_CENTER,
            "Output resolution",
            font_medium(13.0),
            TEXT,
        );
        let chip_h = 32.0;
        let gap = 6.0;
        let chip_w = |r: Resolution| if r == Resolution::HighRes { 88.0 } else { 68.0 };
        let total: f32 = Resolution::ALL.iter().map(|r| chip_w(*r)).sum::<f32>()
            + gap * (Resolution::ALL.len() as f32 - 1.0);
        let mut x = x0 + 168.0;
        let cy = rect.center().y;
        p.text(
            Pos2::new(rect.max.x - 18.0, cy),
            Align2::RIGHT_CENTER,
            self.resolution.detail(),
            font_regular(12.0),
            MUTED,
        );
        let track = Rect::from_min_size(
            Pos2::new(x - 4.0, cy - chip_h / 2.0 - 4.0),
            Vec2::new(total + 8.0, chip_h + 8.0),
        );
        p.rect_filled(track, CornerRadius::same(pill_radius(track.height())), BG0);
        p.rect_stroke(
            track,
            CornerRadius::same(pill_radius(track.height())),
            Stroke::new(1.0, BORDER),
            StrokeKind::Inside,
        );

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
            let (fill, border, text_color) = choice_colors(selected, hovered);
            p.rect_filled(chip, CornerRadius::same(pill_radius(chip_h)), fill);
            if !selected {
                p.rect_stroke(
                    chip,
                    CornerRadius::same(pill_radius(chip_h)),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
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

        p.rect_filled(rect, 0.0, BG1);

        let pad = 32.0;
        let left = rect.min.x + pad;
        let right = rect.max.x - pad;
        let top = rect.min.y;
        let rail_w = 320.0;
        let stage_left = left + rail_w + 28.0;

        brand_mark(
            &p,
            Rect::from_min_size(Pos2::new(left, top + 36.0), Vec2::splat(48.0)),
            false,
        );
        p.text(
            Pos2::new(left + 60.0, top + 42.0),
            Align2::LEFT_TOP,
            "RustShot",
            font_semibold(22.0),
            TEXT,
        );
        p.text(
            Pos2::new(left + 60.0, top + 68.0),
            Align2::LEFT_TOP,
            "KDE Plasma Screenshot Studio",
            font_regular(12.5),
            MUTED,
        );

        p.text(
            Pos2::new(left, top + 128.0),
            Align2::LEFT_TOP,
            "Capture cleanly,",
            font_semibold(32.0),
            TEXT,
        );
        p.text(
            Pos2::new(left, top + 168.0),
            Align2::LEFT_TOP,
            "finish locally.",
            font_semibold(32.0),
            TEXT,
        );
        let sub = p.layout(
            "After capture, a preview opens before anything is saved. Native pixels stay adjustable later in preview.".to_owned(),
            font_regular(13.5),
            MUTED,
            rail_w,
        );
        p.galley(Pos2::new(left, top + 214.0), sub, MUTED);

        let local = Rect::from_min_size(Pos2::new(left, top + 278.0), Vec2::new(248.0, 32.0));
        p.rect_filled(local, CornerRadius::same(16), CARD);
        p.rect_stroke(
            local,
            CornerRadius::same(16),
            Stroke::new(1.0, BORDER),
            StrokeKind::Inside,
        );
        icon(
            &p,
            Icon::Lock,
            Rect::from_center_size(
                Pos2::new(local.min.x + 18.0, local.center().y),
                Vec2::splat(14.0),
            ),
            CYAN,
            1.5,
        );
        p.text(
            Pos2::new(local.min.x + 32.0, local.center().y),
            Align2::LEFT_CENTER,
            "Local only · Nothing is uploaded",
            font_medium(12.0),
            TEXT,
        );

        divider(&p, left, left + rail_w, top + 520.0, BORDER);
        let hints = [
            ("Launch trigger", "PrintScreen"),
            ("Quick mode", "1  2  3"),
            ("Cancel", "Esc"),
            ("Help", "H"),
        ];
        let mut hint_y = top + 540.0;
        icon(
            &p,
            Icon::Keyboard,
            Rect::from_center_size(Pos2::new(left + 8.0, hint_y), Vec2::splat(14.0)),
            MUTED,
            1.4,
        );
        for (label, key) in hints {
            p.text(
                Pos2::new(left + 22.0, hint_y),
                Align2::LEFT_CENTER,
                label,
                font_regular(12.5),
                MUTED,
            );
            let kg = p.layout_no_wrap(key.to_owned(), font_mono(11.5), TEXT);
            let kw = kg.size().x + 14.0;
            let kr = Rect::from_min_size(
                Pos2::new(left + rail_w - kw, hint_y - 11.0),
                Vec2::new(kw, 22.0),
            );
            p.rect_filled(kr, CornerRadius::same(6), BG3);
            p.rect_stroke(
                kr,
                CornerRadius::same(6),
                Stroke::new(1.0, BORDER),
                StrokeKind::Inside,
            );
            p.galley(
                Pos2::new(
                    kr.center().x - kg.size().x / 2.0,
                    kr.center().y - kg.size().y / 2.0,
                ),
                kg,
                TEXT,
            );
            hint_y += 32.0;
        }

        p.text(
            Pos2::new(stage_left, top + 48.0),
            Align2::LEFT_CENTER,
            "Choose capture mode",
            font_semibold(18.0),
            TEXT,
        );
        p.text(
            Pos2::new(right, top + 48.0),
            Align2::RIGHT_CENTER,
            "Wayland · KDE Plasma",
            font_mono(11.5),
            MUTED,
        );

        let gap = 16.0;
        let card_w = (right - stage_left - gap * 2.0) / 3.0;
        let card_h = 360.0;
        let card_y = top + 76.0;
        let r_full = Rect::from_min_size(Pos2::new(stage_left, card_y), Vec2::new(card_w, card_h));
        let r_region = Rect::from_min_size(
            Pos2::new(stage_left + card_w + gap, card_y),
            Vec2::new(card_w, card_h),
        );
        let r_window = Rect::from_min_size(
            Pos2::new(stage_left + (card_w + gap) * 2.0, card_y),
            Vec2::new(card_w, card_h),
        );

        self.draw_card(
            ui,
            r_full,
            0,
            Mode::Full,
            "Full Screen",
            "Captures the entire active display straight into preview.",
            Icon::Monitor,
            "1",
            &ctx,
        );
        self.draw_card(
            ui,
            r_region,
            1,
            Mode::Region,
            "Select Region",
            "Draw a freeform rectangle anywhere across monitors.",
            Icon::Crop,
            "2",
            &ctx,
        );
        self.draw_card(
            ui,
            r_window,
            2,
            Mode::Window,
            "Select Window",
            "Pick any open, covered, or minimized window without shadow.",
            Icon::Window,
            "3",
            &ctx,
        );

        let res_rect = Rect::from_min_size(
            Pos2::new(stage_left, top + 456.0),
            Vec2::new(right - stage_left, 64.0),
        );
        self.draw_resolution_row(ui, &p, res_rect, &ctx);

        let focused = self.focus.unwrap_or(0);
        let (capture_mode, capture_label) = match focused {
            1 => (Mode::Region, "Select Region"),
            2 => (Mode::Window, "Open Window Picker"),
            _ => (Mode::Full, "Capture Full Screen"),
        };
        let capture_w = 220.0;
        let capture_rect = Rect::from_min_size(
            Pos2::new(stage_left, top + 536.0),
            Vec2::new(capture_w, 48.0),
        );
        if button(
            ui,
            capture_rect,
            "launcher_capture",
            ButtonSpec::primary(capture_label, Some(Icon::ArrowRight)).centered(),
        )
        .clicked()
        {
            self.choose(capture_mode, &ctx);
            return;
        }

        p.text(
            Pos2::new(left, rect.max.y - 28.0),
            Align2::LEFT_CENTER,
            "Saved folder: ~/Pictures/Screenshots",
            font_regular(12.0),
            MUTED,
        );
        p.text(
            Pos2::new(right, rect.max.y - 28.0),
            Align2::RIGHT_CENTER,
            "Press Enter to capture   ·   H help   ·   R resolution",
            font_regular(12.0),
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
            .frame(egui::Frame::new().fill(BG1))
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
            .with_inner_size([1240.0, 760.0])
            .with_min_inner_size([1240.0, 760.0])
            .with_max_inner_size([1240.0, 760.0])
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
