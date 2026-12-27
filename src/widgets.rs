//! Custom vector icons and painted buttons used across RustShot.

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};

use crate::theme::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Monitor,
    Crosshair,
    Crop,
    Save,
    Folder,
    Copy,
    Refresh,
    Check,
    Lock,
    Unlock,
    Alert,
    ArrowRight,
    Keyboard,
    Info,
    Eye,
    Pen,
    BoxMark,
    Window,
}

fn pt(rect: Rect, x: f32, y: f32) -> Pos2 {
    Pos2::new(
        rect.min.x + rect.width() * x,
        rect.min.y + rect.height() * y,
    )
}

fn line(p: &egui::Painter, rect: Rect, a: (f32, f32), b: (f32, f32), w: f32, c: Color32) {
    p.line_segment([pt(rect, a.0, a.1), pt(rect, b.0, b.1)], Stroke::new(w, c));
}

fn poly(p: &egui::Painter, rect: Rect, pts: &[(f32, f32)], w: f32, c: Color32) {
    for pair in pts.windows(2) {
        line(p, rect, pair[0], pair[1], w, c);
    }
}

fn arc(
    p: &egui::Painter,
    rect: Rect,
    cx: f32,
    cy: f32,
    r: f32,
    a0: f32,
    a1: f32,
    w: f32,
    c: Color32,
    steps: usize,
) {
    let mut prev: Option<(f32, f32)> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let a = a0 + (a1 - a0) * t;
        let x = cx + r * a.cos();
        let y = cy + r * a.sin();
        if let Some(pa) = prev {
            line(p, rect, pa, (x, y), w, c);
        }
        prev = Some((x, y));
    }
}

/// Paint a crisp vector icon inside `rect` (ideally square).
pub fn icon(p: &egui::Painter, which: Icon, rect: Rect, color: Color32, width: f32) {
    let s = rect.width().min(rect.height());
    // keep the icon square and centered
    let r = Rect::from_center_size(rect.center(), Vec2::splat(s));

    match which {
        Icon::Monitor => {
            let body = Rect::from_min_max(pt(r, 0.07, 0.13), pt(r, 0.93, 0.75));
            p.rect_stroke(
                body,
                CornerRadius::same((s * 0.11) as u8),
                Stroke::new(width, color),
                StrokeKind::Inside,
            );
            line(p, r, (0.5, 0.75), (0.5, 0.87), width, color);
            line(p, r, (0.31, 0.88), (0.69, 0.88), width, color);
            line(p, r, (0.22, 0.63), (0.22, 0.63), width, color);
        }
        Icon::Crosshair => {
            p.circle_stroke(pt(r, 0.5, 0.5), s * 0.27, Stroke::new(width, color));
            line(p, r, (0.5, 0.04), (0.5, 0.24), width, color);
            line(p, r, (0.5, 0.76), (0.5, 0.96), width, color);
            line(p, r, (0.04, 0.5), (0.24, 0.5), width, color);
            line(p, r, (0.76, 0.5), (0.96, 0.5), width, color);
            p.circle_filled(pt(r, 0.5, 0.5), (s * 0.055).max(1.2), color);
        }
        Icon::Crop => {
            poly(
                p,
                r,
                &[(0.28, 0.06), (0.28, 0.72), (0.94, 0.72)],
                width,
                color,
            );
            poly(
                p,
                r,
                &[(0.06, 0.28), (0.72, 0.28), (0.72, 0.94)],
                width,
                color,
            );
        }
        Icon::Save => {
            line(p, r, (0.5, 0.08), (0.5, 0.62), width, color);
            poly(
                p,
                r,
                &[(0.29, 0.43), (0.5, 0.64), (0.71, 0.43)],
                width,
                color,
            );
            poly(
                p,
                r,
                &[(0.13, 0.70), (0.13, 0.90), (0.87, 0.90), (0.87, 0.70)],
                width,
                color,
            );
        }
        Icon::Folder => {
            poly(
                p,
                r,
                &[
                    (0.08, 0.84),
                    (0.08, 0.20),
                    (0.40, 0.20),
                    (0.51, 0.33),
                    (0.92, 0.33),
                    (0.92, 0.84),
                    (0.08, 0.84),
                ],
                width,
                color,
            );
        }
        Icon::Copy => {
            let back = Rect::from_min_max(pt(r, 0.33, 0.08), pt(r, 0.92, 0.68));
            let front = Rect::from_min_max(pt(r, 0.08, 0.32), pt(r, 0.67, 0.92));
            p.rect_stroke(
                back,
                CornerRadius::same((s * 0.12) as u8),
                Stroke::new(width, color),
                StrokeKind::Inside,
            );
            p.rect_stroke(
                front,
                CornerRadius::same((s * 0.12) as u8),
                Stroke::new(width, color),
                StrokeKind::Inside,
            );
            // fill the front to hide overlapping lines
            let inner = front.shrink(width * 0.7);
            p.rect_filled(
                inner,
                CornerRadius::same((s * 0.07) as u8),
                Color32::TRANSPARENT,
            );
        }
        Icon::Refresh => {
            let cx = 0.5;
            let cy = 0.5;
            let rad = 0.31;
            arc(
                p,
                r,
                cx,
                cy,
                rad,
                -std::f32::consts::FRAC_PI_2 * 0.35,
                std::f32::consts::PI * 1.48,
                width,
                color,
                26,
            );
            // arrowhead at the start of the arc (upper right)
            let a = -std::f32::consts::FRAC_PI_2 * 0.35;
            let tip = (cx + rad * a.cos(), cy + rad * a.sin());
            line(p, r, (tip.0 - 0.17, tip.1 - 0.02), tip, width, color);
            line(p, r, (tip.0 + 0.02, tip.1 - 0.19), tip, width, color);
        }
        Icon::Check => {
            poly(
                p,
                r,
                &[(0.15, 0.53), (0.40, 0.77), (0.86, 0.24)],
                width,
                color,
            );
        }
        Icon::Lock => {
            let body = Rect::from_min_max(pt(r, 0.18, 0.45), pt(r, 0.82, 0.90));
            p.rect_stroke(
                body,
                CornerRadius::same((s * 0.12) as u8),
                Stroke::new(width, color),
                StrokeKind::Inside,
            );
            arc(
                p,
                r,
                0.5,
                0.45,
                0.21,
                std::f32::consts::PI,
                std::f32::consts::TAU,
                width,
                color,
                16,
            );
            line(p, r, (0.5, 0.60), (0.5, 0.75), width, color);
        }
        Icon::Unlock => {
            let body = Rect::from_min_max(pt(r, 0.18, 0.45), pt(r, 0.82, 0.90));
            p.rect_stroke(
                body,
                CornerRadius::same((s * 0.12) as u8),
                Stroke::new(width, color),
                StrokeKind::Inside,
            );
            arc(
                p,
                r,
                0.5,
                0.45,
                0.21,
                std::f32::consts::PI,
                std::f32::consts::TAU * 0.86,
                width,
                color,
                16,
            );
            line(p, r, (0.5, 0.60), (0.5, 0.75), width, color);
        }
        Icon::Alert | Icon::Info => {
            p.circle_stroke(pt(r, 0.5, 0.5), s * 0.40, Stroke::new(width, color));
            line(p, r, (0.5, 0.44), (0.5, 0.72), width, color);
            p.circle_filled(pt(r, 0.5, 0.28), (s * 0.06).max(1.3), color);
        }
        Icon::ArrowRight => {
            line(p, r, (0.14, 0.5), (0.84, 0.5), width, color);
            poly(
                p,
                r,
                &[(0.58, 0.24), (0.84, 0.5), (0.58, 0.76)],
                width,
                color,
            );
        }
        Icon::Keyboard => {
            let body = Rect::from_min_max(pt(r, 0.05, 0.20), pt(r, 0.95, 0.80));
            p.rect_stroke(
                body,
                CornerRadius::same((s * 0.14) as u8),
                Stroke::new(width, color),
                StrokeKind::Inside,
            );
            for row in 0..2 {
                let y = 0.38 + row as f32 * 0.15;
                for col in 0..4 {
                    let x = 0.22 + col as f32 * 0.18;
                    p.circle_filled(pt(r, x, y), (s * 0.035).max(1.0), color);
                }
            }
            line(p, r, (0.30, 0.68), (0.70, 0.68), width, color);
        }
        Icon::Eye => {
            poly(
                p,
                r,
                &[
                    (0.08, 0.50),
                    (0.27, 0.27),
                    (0.50, 0.18),
                    (0.73, 0.27),
                    (0.92, 0.50),
                    (0.73, 0.73),
                    (0.50, 0.82),
                    (0.27, 0.73),
                    (0.08, 0.50),
                ],
                width,
                color,
            );
            p.circle_stroke(pt(r, 0.5, 0.5), s * 0.17, Stroke::new(width, color));
            p.circle_filled(pt(r, 0.5, 0.5), (s * 0.06).max(1.1), color);
        }
        Icon::Pen => {
            line(p, r, (0.22, 0.78), (0.70, 0.30), width, color);
            poly(
                p,
                r,
                &[(0.62, 0.22), (0.78, 0.22), (0.78, 0.38)],
                width,
                color,
            );
            line(p, r, (0.18, 0.82), (0.30, 0.70), width, color);
        }
        Icon::BoxMark => {
            let body = Rect::from_min_max(pt(r, 0.16, 0.20), pt(r, 0.84, 0.80));
            p.rect_stroke(
                body,
                CornerRadius::same((s * 0.08) as u8),
                Stroke::new(width, color),
                StrokeKind::Inside,
            );
        }
        Icon::Window => {
            let body = Rect::from_min_max(pt(r, 0.10, 0.16), pt(r, 0.90, 0.84));
            p.rect_stroke(
                body,
                CornerRadius::same((s * 0.10) as u8),
                Stroke::new(width, color),
                StrokeKind::Inside,
            );
            line(p, r, (0.10, 0.36), (0.90, 0.36), width, color);
            p.circle_filled(pt(r, 0.24, 0.26), (s * 0.035).max(1.0), color);
            p.circle_filled(pt(r, 0.36, 0.26), (s * 0.035).max(1.0), color);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
}

pub struct ButtonSpec<'a> {
    pub label: &'a str,
    pub icon: Option<Icon>,
    pub shortcut: Option<&'a str>,
    pub kind: ButtonKind,
    pub enabled: bool,
    /// Left-align content (used in the sidebar); otherwise centre it.
    pub align_left: bool,
}

impl<'a> ButtonSpec<'a> {
    pub fn primary(label: &'a str, icon: Option<Icon>) -> Self {
        Self {
            label,
            icon,
            shortcut: None,
            kind: ButtonKind::Primary,
            enabled: true,
            align_left: true,
        }
    }
    pub fn secondary(label: &'a str, icon: Option<Icon>) -> Self {
        Self {
            label,
            icon,
            shortcut: None,
            kind: ButtonKind::Secondary,
            enabled: true,
            align_left: true,
        }
    }
    pub fn ghost(label: &'a str, icon: Option<Icon>) -> Self {
        Self {
            label,
            icon,
            shortcut: None,
            kind: ButtonKind::Ghost,
            enabled: true,
            align_left: true,
        }
    }
    pub fn shortcut(mut self, s: &'a str) -> Self {
        self.shortcut = Some(s);
        self
    }
    pub fn centered(mut self) -> Self {
        self.align_left = false;
        self
    }
}

/// Keyboard-focus ring drawn just outside a painted control.
pub fn focus_ring(p: &egui::Painter, rect: Rect, radius: u8) {
    p.rect_stroke(
        rect.expand(2.0),
        CornerRadius::same(radius.saturating_add(2)),
        Stroke::new(1.5, ACCENT),
        StrokeKind::Outside,
    );
}

/// Painted button occupying an exact rectangle. Returns the interaction response.
pub fn button(
    ui: &mut Ui,
    rect: Rect,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    spec: ButtonSpec<'_>,
) -> Response {
    let id = ui.scope_id().with(id_salt);
    let sense = if spec.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect, id, sense);
    if spec.enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.gained_focus() {
        resp.scroll_to_me(Some(egui::Align::Center));
    }

    let hovered = spec.enabled && resp.hovered();
    let pressed = spec.enabled && resp.is_pointer_button_down_on();

    let (fill, border, fg) = match spec.kind {
        ButtonKind::Primary => {
            if !spec.enabled {
                (alpha(BORDER, 120), Color32::TRANSPARENT, FAINT)
            } else if pressed {
                (
                    Color32::from_rgb(210, 98, 44),
                    Color32::TRANSPARENT,
                    ACCENT_TEXT,
                )
            } else if hovered {
                (ACCENT_HOT, alpha(Color32::WHITE, 40), ACCENT_TEXT)
            } else {
                (ACCENT, Color32::TRANSPARENT, ACCENT_TEXT)
            }
        }
        ButtonKind::Secondary => {
            if !spec.enabled {
                (BG2, BORDER_SOFT, FAINT)
            } else if pressed {
                (BG2, ACCENT, TEXT)
            } else if hovered {
                (CARD_HOVER, alpha(ACCENT, 170), TEXT)
            } else {
                (BG3, BORDER, TEXT_SOFT)
            }
        }
        ButtonKind::Ghost => {
            if !spec.enabled {
                (Color32::TRANSPARENT, Color32::TRANSPARENT, FAINT)
            } else if pressed {
                (BG2, alpha(BORDER, 150), TEXT)
            } else if hovered {
                (alpha(Color32::WHITE, 10), alpha(BORDER, 120), TEXT)
            } else {
                (Color32::TRANSPARENT, Color32::TRANSPARENT, MUTED)
            }
        }
    };

    let p = ui.painter_at(rect.expand(5.0));
    if spec.kind == ButtonKind::Primary && spec.enabled && !pressed {
        // soft warm shadow under the primary action
        for i in 1..=3 {
            let grow = i as f32 * 1.2;
            p.rect_filled(
                rect.expand(grow).translate(Vec2::new(0.0, 2.0)),
                CornerRadius::same(11 + i as u8),
                alpha(ACCENT, (10 - i * 2).max(0) as u8),
            );
        }
    }
    p.rect_filled(rect, CornerRadius::same(11), fill);
    if border != Color32::TRANSPARENT {
        p.rect_stroke(
            rect,
            CornerRadius::same(11),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
    }
    if hovered && spec.kind == ButtonKind::Secondary {
        // subtle top highlight
        let top = Rect::from_min_size(
            rect.min + Vec2::new(11.0, 1.0),
            Vec2::new(rect.width() - 22.0, 1.0),
        );
        p.rect_filled(top, CornerRadius::ZERO, alpha(Color32::WHITE, 14));
    }

    let font = font_semibold(15.5);
    let galley = p.layout_no_wrap(spec.label.to_owned(), font, fg);
    let icon_size = 18.0;
    let icon_gap = 10.0;
    let has_label = !spec.label.is_empty();

    // Shortcut keycap on the right
    let mut right_reserved = 14.0;
    if let Some(sc) = spec.shortcut {
        let sc_font = font_mono(11.5);
        let sc_galley = p.layout_no_wrap(sc.to_owned(), sc_font, fg);
        let sc_w = sc_galley.size().x + 14.0;
        let sc_h = 22.0;
        let sc_rect = Rect::from_center_size(
            Pos2::new(rect.max.x - 12.0 - sc_w / 2.0, rect.center().y),
            Vec2::new(sc_w, sc_h),
        );
        let (bg, bd, tc) = match spec.kind {
            ButtonKind::Primary => (
                alpha(ACCENT_TEXT, 30),
                Color32::TRANSPARENT,
                alpha(ACCENT_TEXT, 210),
            ),
            _ => (BG0, BORDER, MUTED),
        };
        p.rect_filled(sc_rect, CornerRadius::same(6), bg);
        if bd != Color32::TRANSPARENT {
            p.rect_stroke(
                sc_rect,
                CornerRadius::same(6),
                Stroke::new(1.0, bd),
                StrokeKind::Inside,
            );
        }
        p.galley(
            Pos2::new(
                sc_rect.center().x - sc_galley.size().x / 2.0,
                sc_rect.center().y - sc_galley.size().y / 2.0,
            ),
            sc_galley_with_color(&p, sc, 11.5, tc),
            tc,
        );
        right_reserved = rect.max.x - sc_rect.min.x + 10.0;
    }

    let content_w = if spec.align_left {
        let mut x = rect.min.x + 15.0;
        if let Some(ic) = spec.icon {
            let ir = Rect::from_center_size(
                Pos2::new(x + icon_size / 2.0, rect.center().y),
                Vec2::splat(icon_size),
            );
            icon(&p, ic, ir, fg, 1.8);
            x += icon_size + icon_gap;
        }
        if has_label {
            p.galley(
                Pos2::new(x, rect.center().y - galley.size().y / 2.0),
                galley,
                fg,
            );
        }
        x
    } else {
        let total = if spec.icon.is_some() {
            if has_label {
                icon_size + icon_gap + galley.size().x
            } else {
                icon_size
            }
        } else {
            galley.size().x
        };
        let avail = rect.width() - right_reserved;
        let mut x = rect.center().x - total / 2.0;
        if let Some(ic) = spec.icon {
            let ir = Rect::from_center_size(
                Pos2::new(x + icon_size / 2.0, rect.center().y),
                Vec2::splat(icon_size),
            );
            icon(&p, ic, ir, fg, 1.8);
            x += icon_size + if has_label { icon_gap } else { 0.0 };
        }
        if has_label {
            p.galley(
                Pos2::new(x, rect.center().y - galley.size().y / 2.0),
                galley,
                fg,
            );
        } else {
            // keep icon perfectly centred when there is no label
            let _ = avail;
        }
        x
    };
    let _ = content_w;

    if spec.enabled && resp.has_focus() {
        focus_ring(&p, rect, 11);
    }

    resp
}

fn sc_galley_with_color(
    p: &egui::Painter,
    text: &str,
    size: f32,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    p.layout_no_wrap(text.to_owned(), font_mono(size), color)
}

/// Draw a brand mark (rounded accent tile + reticle) inside `rect`.
pub fn brand_mark(p: &egui::Painter, rect: Rect, with_glow: bool) {
    let r = rect.width().min(rect.height());
    let tile = Rect::from_center_size(rect.center(), Vec2::splat(r));
    let radius = (r * 0.26) as u8;
    if with_glow {
        for i in 1..=4 {
            p.rect_filled(
                tile.expand(i as f32 * 1.8),
                CornerRadius::same((radius as u16 + i * 2).min(255) as u8),
                alpha(ACCENT, 16 - i as u8 * 3),
            );
        }
    }
    // dark tile with warm gradient feel
    p.rect_filled(tile, CornerRadius::same(radius), BG0);
    p.rect_stroke(
        tile,
        CornerRadius::same(radius),
        Stroke::new(1.0, alpha(ACCENT, 180)),
        StrokeKind::Inside,
    );
    let c = tile.center();
    let ring = r * 0.25;
    p.circle_stroke(c, ring, Stroke::new((r * 0.075).max(2.0), ACCENT));
    // ticks
    let w = (r * 0.06).max(2.0);
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let a = Pos2::new(c.x + dx * r * 0.33, c.y + dy * r * 0.33);
        let b = Pos2::new(c.x + dx * r * 0.45, c.y + dy * r * 0.45);
        p.line_segment([a, b], Stroke::new(w, ACCENT_HOT));
    }
    p.circle_filled(c, (r * 0.085).max(2.0), CYAN);
}

/// A tiny status/feature pill with an icon and text. Returns the painted rect.
pub fn badge(
    p: &egui::Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    icon_kind: Option<Icon>,
    fg: Color32,
    bg: Color32,
    border: Color32,
) -> Rect {
    let font = font_mono(11.0);
    let galley = p.layout_no_wrap(text.to_owned(), font.clone(), fg);
    let pad_x = 9.0;
    let icon_w = if icon_kind.is_some() { 15.0 } else { 0.0 };
    let w = galley.size().x + pad_x * 2.0 + icon_w + if icon_kind.is_some() { 5.0 } else { 0.0 };
    let h = 24.0;
    let rect = anchor.anchor_size(pos, Vec2::new(w, h));
    p.rect_filled(rect, CornerRadius::same(12), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let mut x = rect.min.x + pad_x;
    if let Some(ic) = icon_kind {
        let ir = Rect::from_center_size(Pos2::new(x + 6.5, rect.center().y), Vec2::splat(13.0));
        icon(p, ic, ir, fg, 1.6);
        x += 15.0 + 5.0;
    }
    let g = p.layout_no_wrap(text.to_owned(), font, fg);
    p.galley(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, fg);
    rect
}
