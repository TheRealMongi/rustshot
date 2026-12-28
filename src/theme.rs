//! Visual theme, bundled fonts and small painting helpers for RustShot.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use egui::{
    epaint::Mesh, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Pos2, Rect, Stroke, TextStyle, Vec2,
};

// ── Darkroom Studio palette ──────────────────────────────────────────────────
pub const BG0: Color32 = Color32::from_rgb(12, 14, 19); // surface-dim
pub const BG1: Color32 = Color32::from_rgb(17, 19, 24); // surface
pub const BG2: Color32 = Color32::from_rgb(26, 27, 33); // surface-container-low
pub const BG3: Color32 = Color32::from_rgb(40, 42, 47); // surface-container-high
pub const CARD: Color32 = Color32::from_rgb(30, 32, 37); // surface-container
pub const CARD_HOVER: Color32 = Color32::from_rgb(51, 53, 58);
pub const BORDER: Color32 = Color32::from_rgb(46, 48, 54);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(46, 48, 54);

pub const TEXT: Color32 = Color32::from_rgb(226, 226, 233);
pub const TEXT_SOFT: Color32 = Color32::from_rgb(226, 226, 233);
pub const MUTED: Color32 = Color32::from_rgb(170, 171, 177);
pub const FAINT: Color32 = Color32::from_rgb(117, 119, 125);

pub const ACCENT: Color32 = Color32::from_rgb(255, 181, 158);
pub const ACCENT_HOT: Color32 = Color32::from_rgb(227, 110, 73);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(94, 23, 0);
pub const CYAN: Color32 = Color32::from_rgb(126, 214, 200);
pub const SECONDARY_CONTAINER: Color32 = Color32::from_rgb(0, 115, 103);
pub const ON_SECONDARY_CONTAINER: Color32 = Color32::from_rgb(156, 244, 229);
pub const SUCCESS: Color32 = Color32::from_rgb(126, 214, 200);
pub const SUCCESS_BG: Color32 = Color32::from_rgb(0, 55, 49);
pub const DANGER: Color32 = Color32::from_rgb(255, 180, 171);
pub const DANGER_BG: Color32 = Color32::from_rgb(147, 0, 10);
pub const WARN: Color32 = Color32::from_rgb(255, 181, 158);
pub const WARN_BG: Color32 = Color32::from_rgb(78, 17, 0);

/// Selected and idle chip colours used by segmented controls.
pub fn choice_colors(selected: bool, hovered: bool) -> (Color32, Color32, Color32) {
    if selected {
        (
            SECONDARY_CONTAINER,
            SECONDARY_CONTAINER,
            ON_SECONDARY_CONTAINER,
        )
    } else if hovered {
        (BG3, CYAN, TEXT)
    } else {
        (BG3, BORDER_SOFT, MUTED)
    }
}

pub fn pill_radius(height: f32) -> u8 {
    (height * 0.5).round().clamp(8.0, 32.0) as u8
}

pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

// ── Named font families ──────────────────────────────────────────────────────
pub fn family(name: &str) -> FontFamily {
    FontFamily::Name(name.into())
}
pub fn regular() -> FontFamily {
    family("rs-regular")
}
pub fn medium() -> FontFamily {
    family("rs-medium")
}
pub fn semibold() -> FontFamily {
    family("rs-semibold")
}
pub fn bold() -> FontFamily {
    family("rs-bold")
}
pub fn mono() -> FontFamily {
    family("rs-mono")
}

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, regular())
}
pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, medium())
}
pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, semibold())
}
pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, bold())
}
pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, mono())
}

/// Register bundled Noto Sans fonts and apply the dark RustShot style.
pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    let faces: &[(&str, &[u8])] = &[
        (
            "rs-regular",
            include_bytes!("../assets/fonts/NotoSans-Regular.ttf"),
        ),
        (
            "rs-medium",
            include_bytes!("../assets/fonts/NotoSans-Medium.ttf"),
        ),
        (
            "rs-semibold",
            include_bytes!("../assets/fonts/NotoSans-SemiBold.ttf"),
        ),
        (
            "rs-bold",
            include_bytes!("../assets/fonts/NotoSans-Bold.ttf"),
        ),
        (
            "rs-mono",
            include_bytes!("../assets/fonts/NotoSansMono-Regular.ttf"),
        ),
    ];

    for (name, bytes) in faces {
        fonts
            .font_data
            .insert((*name).to_owned(), Arc::new(FontData::from_static(bytes)));
    }

    fonts
        .families
        .insert(FontFamily::Proportional, vec!["rs-regular".into()]);
    fonts
        .families
        .insert(FontFamily::Monospace, vec!["rs-mono".into()]);
    for (name, key) in [
        ("rs-regular", "rs-regular"),
        ("rs-medium", "rs-medium"),
        ("rs-semibold", "rs-semibold"),
        ("rs-bold", "rs-bold"),
        ("rs-mono", "rs-mono"),
    ] {
        fonts
            .families
            .insert(FontFamily::Name(name.into()), vec![key.into()]);
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::Dark);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.text_styles = [
        (TextStyle::Heading, font_semibold(26.0)),
        (TextStyle::Body, font_regular(15.0)),
        (TextStyle::Button, font_semibold(15.0)),
        (TextStyle::Small, font_regular(12.5)),
        (TextStyle::Monospace, font_mono(13.0)),
    ]
    .into();

    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = BG0;
    visuals.window_fill = BG1;
    visuals.extreme_bg_color = BG0;
    visuals.faint_bg_color = BG2;
    visuals.text_edit_bg_color = Some(BG0);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.menu_corner_radius = CornerRadius::same(12);
    visuals.selection.bg_fill = alpha(ACCENT, 110);
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    visuals.hyperlink_color = CYAN;

    let w = &mut visuals.widgets;
    for v in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        v.corner_radius = CornerRadius::same(12);
        v.bg_fill = BG3;
        v.weak_bg_fill = BG3;
        v.bg_stroke = Stroke::new(1.0, BORDER);
        v.fg_stroke = Stroke::new(1.0, TEXT);
        v.expansion = 0.0;
    }
    w.noninteractive.bg_fill = CARD;
    w.noninteractive.weak_bg_fill = CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SOFT);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.weak_bg_fill = BG3;
    w.inactive.bg_fill = BG3;
    w.hovered.weak_bg_fill = CARD_HOVER;
    w.hovered.bg_fill = CARD_HOVER;
    w.hovered.bg_stroke = Stroke::new(1.0, alpha(ACCENT, 160));
    w.active.weak_bg_fill = BG2;
    w.active.bg_fill = BG2;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);

    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 9.0);
    style.spacing.interact_size = Vec2::new(40.0, 36.0);
    style.animation_time = if reduced_motion() { 0.0 } else { 0.12 };
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// True when Plasma animation speed is Instant (`AnimationDurationFactor` 0).
pub fn reduced_motion() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(detect_reduced_motion)
}

fn detect_reduced_motion() -> bool {
    let Some(path) = kdeglobals_path() else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    animation_duration_factor(&text).is_some_and(|factor| factor <= 0.0)
}

fn kdeglobals_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        let dir = PathBuf::from(xdg);
        if !dir.as_os_str().is_empty() {
            return Some(dir.join("kdeglobals"));
        }
    }
    dirs::home_dir().map(|home| home.join(".config/kdeglobals"))
}

fn animation_duration_factor(text: &str) -> Option<f64> {
    let mut in_kde = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_kde = line.eq_ignore_ascii_case("[KDE]");
            continue;
        }
        if !in_kde {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "AnimationDurationFactor" {
            return value.trim().parse().ok();
        }
    }
    None
}

// ── Painting helpers ─────────────────────────────────────────────────────────

/// Paint a vertical two-colour linear gradient inside `rect`.
pub fn vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 1, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Subtle ambient glow: concentric translucent circles fading into the background.
pub fn radial_glow(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    layers: usize,
) {
    for i in 0..layers {
        let t = (i as f32 + 1.0) / layers as f32;
        let r = radius * t;
        let a = ((1.0 - t).powf(2.0) * 26.0) as u8;
        if a == 0 {
            continue;
        }
        painter.circle_filled(center, r, alpha(color, a));
    }
}

/// Rounded studio panel with a hairline border and no drop shadow.
pub fn card(painter: &egui::Painter, rect: Rect, radius: u8, fill: Color32, border: Color32) {
    painter.rect_filled(rect, CornerRadius::same(radius), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
}

/// Thin divider line.
pub fn divider(painter: &egui::Painter, x0: f32, x1: f32, y: f32, color: Color32) {
    painter.line_segment(
        [Pos2::new(x0, y), Pos2::new(x1, y)],
        Stroke::new(1.0, color),
    );
}

/// App icon rendered procedurally to RGBA: carbon tile, copper crop corners, sage focus.
pub fn app_icon_rgba(size: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let s = size as f32;
    let radius = s * 0.22;
    let cx = s / 2.0;
    let cy = s / 2.0;

    let inside_round_rect = |x: f32, y: f32, m: f32, r: f32| -> bool {
        let x0 = m;
        let y0 = m;
        let x1 = s - m;
        let y1 = s - m;
        if x < x0 || x > x1 || y < y0 || y > y1 {
            return false;
        }
        let corners = [
            (x0 + r, y0 + r, x < x0 + r && y < y0 + r),
            (x1 - r, y0 + r, x > x1 - r && y < y0 + r),
            (x0 + r, y1 - r, x < x0 + r && y > y1 - r),
            (x1 - r, y1 - r, x > x1 - r && y > y1 - r),
        ];
        for (ccx, ccy, active) in corners {
            if active {
                let dx = x - ccx;
                let dy = y - ccy;
                if dx * dx + dy * dy > r * r {
                    return false;
                }
            }
        }
        true
    };

    let stroke = (s * 0.055).max(2.0);
    let inset = s * 0.22;
    let arm = s * 0.16;
    let ring_r = s * 0.14;
    let ring_w = s * 0.045;

    for py in 0..size {
        for px in 0..size {
            let x = px as f32 + 0.5;
            let y = py as f32 + 0.5;
            let idx = (py * size + px) * 4;

            if !inside_round_rect(x, y, 0.0, radius) {
                continue;
            }

            let mut col = [40u8, 42, 47];
            let dx = x - cx;
            let dy = y - cy;
            let dist = (dx * dx + dy * dy).sqrt();

            let near_left = (x - inset).abs() <= stroke * 0.5 && y >= inset && y <= inset + arm;
            let near_left_h = (y - inset).abs() <= stroke * 0.5 && x >= inset && x <= inset + arm;
            let near_right =
                (x - (s - inset)).abs() <= stroke * 0.5 && y >= inset && y <= inset + arm;
            let near_right_h =
                (y - inset).abs() <= stroke * 0.5 && x <= s - inset && x >= s - inset - arm;
            let near_bl =
                (x - inset).abs() <= stroke * 0.5 && y <= s - inset && y >= s - inset - arm;
            let near_bl_h =
                (y - (s - inset)).abs() <= stroke * 0.5 && x >= inset && x <= inset + arm;
            let near_br =
                (x - (s - inset)).abs() <= stroke * 0.5 && y <= s - inset && y >= s - inset - arm;
            let near_br_h =
                (y - (s - inset)).abs() <= stroke * 0.5 && x <= s - inset && x >= s - inset - arm;

            if near_left
                || near_left_h
                || near_right
                || near_right_h
                || near_bl
                || near_bl_h
                || near_br
                || near_br_h
            {
                col = [255, 181, 158];
            }

            if (dist - ring_r).abs() <= ring_w * 0.5 {
                col = [126, 214, 200];
            }

            rgba[idx] = col[0];
            rgba[idx + 1] = col[1];
            rgba[idx + 2] = col[2];
            rgba[idx + 3] = 255;
        }
    }
    rgba
}

pub fn app_icon() -> egui::IconData {
    let size = 128usize;
    egui::IconData {
        rgba: app_icon_rgba(size),
        width: size as u32,
        height: size as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instant_plasma_animation_speed_is_reduced_motion() {
        let text = "\
[KDE]
AnimationDurationFactor=0
";
        assert_eq!(animation_duration_factor(text), Some(0.0));
        assert!(animation_duration_factor(text).is_some_and(|factor| factor <= 0.0));
    }

    #[test]
    fn default_or_missing_animation_speed_keeps_motion() {
        assert_eq!(
            animation_duration_factor("[KDE]\nLookAndFeelPackage=breeze\n"),
            None
        );
        assert_eq!(
            animation_duration_factor("[KDE]\nAnimationDurationFactor=1\n"),
            Some(1.0)
        );
        assert_eq!(
            animation_duration_factor("[Other]\nAnimationDurationFactor=0\n"),
            None
        );
    }
}
