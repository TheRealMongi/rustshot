//! Shared software drawing for browser and file-manager window mockups.
//!
//! Text is rasterized from bundled UI fonts: Liberation Sans for Windows
//! chrome (the metric-compatible stand-in for Segoe UI) and Noto Sans for
//! macOS and Linux chrome (the stand-in for SF Pro, and the KDE UI font).

use std::sync::OnceLock;

use fontdue::{Font, FontSettings};
use image::{Rgba, RgbaImage};

use crate::decor::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiFont {
    /// Windows chrome: Liberation Sans, used in place of Segoe UI.
    Windows,
    /// macOS and Linux chrome: Noto Sans, used in place of SF Pro and as the
    /// KDE / GNOME UI face.
    Sans,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
}

struct FontSet {
    windows: Font,
    windows_bold: Font,
    sans: Font,
    sans_medium: Font,
    sans_semibold: Font,
}

fn fonts() -> &'static FontSet {
    static FONTS: OnceLock<FontSet> = OnceLock::new();
    FONTS.get_or_init(|| {
        let load = |bytes: &'static [u8]| {
            Font::from_bytes(bytes, FontSettings::default()).expect("bundled UI font")
        };
        FontSet {
            windows: load(include_bytes!("../assets/fonts/LiberationSans-Regular.ttf")),
            windows_bold: load(include_bytes!("../assets/fonts/LiberationSans-Bold.ttf")),
            sans: load(include_bytes!("../assets/fonts/NotoSans-Regular.ttf")),
            sans_medium: load(include_bytes!("../assets/fonts/NotoSans-Medium.ttf")),
            sans_semibold: load(include_bytes!("../assets/fonts/NotoSans-SemiBold.ttf")),
        }
    })
}

fn face(font: UiFont, weight: Weight) -> &'static Font {
    let set = fonts();
    match (font, weight) {
        (UiFont::Windows, Weight::Regular) => &set.windows,
        (UiFont::Windows, Weight::Medium | Weight::Semibold) => &set.windows_bold,
        (UiFont::Sans, Weight::Regular) => &set.sans,
        (UiFont::Sans, Weight::Medium) => &set.sans_medium,
        (UiFont::Sans, Weight::Semibold) => &set.sans_semibold,
    }
}

pub fn scale(base_w: u32) -> f32 {
    (base_w as f32 / 1280.0).clamp(0.55, 2.6)
}

pub fn text_width(text: &str, px: f32, font: UiFont, weight: Weight) -> f32 {
    let face = face(font, weight);
    text.chars()
        .map(|ch| face.metrics(ch, px).advance_width)
        .sum()
}

/// Draw `text` with its vertical centre on `cy`. Returns the advance width.
pub fn draw_text(
    img: &mut RgbaImage,
    x: f32,
    cy: f32,
    text: &str,
    px: f32,
    color: Rgb,
    alpha: f32,
    font: UiFont,
    weight: Weight,
) -> f32 {
    if text.is_empty() || px < 4.0 || alpha <= 0.0 {
        return 0.0;
    }
    let face = face(font, weight);
    let baseline = cy + px * 0.36;
    let mut pen = x;
    for ch in text.chars() {
        let (metrics, bitmap) = face.rasterize(ch, px);
        let gx = pen + metrics.xmin as f32;
        let gy = baseline - metrics.height as f32 - metrics.ymin as f32;
        blit_coverage(
            img,
            gx,
            gy,
            metrics.width,
            metrics.height,
            &bitmap,
            color,
            alpha,
        );
        pen += metrics.advance_width;
    }
    pen - x
}

pub fn draw_text_clipped(
    img: &mut RgbaImage,
    x: f32,
    cy: f32,
    max_w: f32,
    text: &str,
    px: f32,
    color: Rgb,
    alpha: f32,
    font: UiFont,
    weight: Weight,
) -> f32 {
    if max_w <= 0.0 {
        return 0.0;
    }
    if text_width(text, px, font, weight) <= max_w {
        return draw_text(img, x, cy, text, px, color, alpha, font, weight);
    }
    let ellipsis = "…";
    let ell_w = text_width(ellipsis, px, font, weight);
    let mut kept = String::new();
    for ch in text.chars() {
        let mut next = kept.clone();
        next.push(ch);
        if text_width(&next, px, font, weight) + ell_w > max_w {
            break;
        }
        kept = next;
    }
    kept.push_str(ellipsis);
    draw_text(img, x, cy, &kept, px, color, alpha, font, weight)
}

fn blit_coverage(
    img: &mut RgbaImage,
    x: f32,
    y: f32,
    w: usize,
    h: usize,
    bitmap: &[u8],
    color: Rgb,
    alpha: f32,
) {
    if w == 0 || h == 0 {
        return;
    }
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    for row in 0..h {
        for col in 0..w {
            let cov = bitmap[row * w + col] as f32 / 255.0;
            if cov <= 0.0 {
                continue;
            }
            let px = x0 + col as i32;
            let py = y0 + row as i32;
            if px < 0 || py < 0 {
                continue;
            }
            blend_at(img, px as u32, py as u32, color, alpha * cov);
        }
    }
}

pub fn fill_rect(img: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, color: Rgb, alpha: f32) {
    if w <= 0.0 || h <= 0.0 || alpha <= 0.0 {
        return;
    }
    let x0 = x.floor().max(0.0) as u32;
    let y0 = y.floor().max(0.0) as u32;
    let x1 = (x + w).ceil().min(img.width() as f32).max(0.0) as u32;
    let y1 = (y + h).ceil().min(img.height() as f32).max(0.0) as u32;
    for py in y0..y1 {
        for px in x0..x1 {
            let ox =
                (px as f32 + 1.0).min(x + w).min(img.width() as f32) - (px as f32).max(x).max(0.0);
            let oy =
                (py as f32 + 1.0).min(y + h).min(img.height() as f32) - (py as f32).max(y).max(0.0);
            let cov = (ox.clamp(0.0, 1.0) * oy.clamp(0.0, 1.0)).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_at(img, px, py, color, alpha * cov);
            }
        }
    }
}

pub fn fill_round_rect(
    img: &mut RgbaImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: Rgb,
    alpha: f32,
) {
    if w <= 0.0 || h <= 0.0 || alpha <= 0.0 {
        return;
    }
    let x0 = x.floor().max(0.0) as u32;
    let y0 = y.floor().max(0.0) as u32;
    let x1 = (x + w).ceil().min(img.width() as f32).max(0.0) as u32;
    let y1 = (y + h).ceil().min(img.height() as f32).max(0.0) as u32;
    for py in y0..y1 {
        for px in x0..x1 {
            let cov = round_rect_coverage(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r);
            if cov > 0.0 {
                blend_at(img, px, py, color, alpha * cov);
            }
        }
    }
}

/// Rounded on the top edge only, square where it meets the toolbar below.
pub fn fill_tab(img: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgb) {
    let r = r.min(w * 0.5).min(h);
    fill_round_rect(img, x, y, w, h, r, color, 1.0);
    fill_rect(img, x, y + h - r, w, r, color, 1.0);
}

pub fn stroke_round_rect(
    img: &mut RgbaImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    thickness: f32,
    color: Rgb,
    alpha: f32,
) {
    if w <= 0.0 || h <= 0.0 || thickness <= 0.0 || alpha <= 0.0 {
        return;
    }
    let x0 = (x - 1.0).floor().max(0.0) as u32;
    let y0 = (y - 1.0).floor().max(0.0) as u32;
    let x1 = (x + w + 1.0).ceil().min(img.width() as f32).max(0.0) as u32;
    let y1 = (y + h + 1.0).ceil().min(img.height() as f32).max(0.0) as u32;
    let outer = thickness * 0.5;
    for py in y0..y1 {
        for px in x0..x1 {
            let d = round_rect_distance(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r).abs();
            let cov = (outer + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_at(img, px, py, color, alpha * cov);
            }
        }
    }
}

pub fn fill_circle(img: &mut RgbaImage, cx: f32, cy: f32, r: f32, color: Rgb, alpha: f32) {
    if r <= 0.0 || alpha <= 0.0 {
        return;
    }
    let x0 = (cx - r - 1.0).floor().max(0.0) as u32;
    let y0 = (cy - r - 1.0).floor().max(0.0) as u32;
    let x1 = (cx + r + 1.0).ceil().min(img.width() as f32).max(0.0) as u32;
    let y1 = (cy + r + 1.0).ceil().min(img.height() as f32).max(0.0) as u32;
    for py in y0..y1 {
        for px in x0..x1 {
            let d = ((px as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt();
            let cov = (r + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_at(img, px, py, color, alpha * cov);
            }
        }
    }
}

pub fn fill_ring(
    img: &mut RgbaImage,
    cx: f32,
    cy: f32,
    r_outer: f32,
    r_inner: f32,
    color: Rgb,
    alpha: f32,
) {
    if r_outer <= 0.0 || alpha <= 0.0 {
        return;
    }
    let x0 = (cx - r_outer - 1.0).floor().max(0.0) as u32;
    let y0 = (cy - r_outer - 1.0).floor().max(0.0) as u32;
    let x1 = (cx + r_outer + 1.0).ceil().min(img.width() as f32).max(0.0) as u32;
    let y1 = (cy + r_outer + 1.0)
        .ceil()
        .min(img.height() as f32)
        .max(0.0) as u32;
    for py in y0..y1 {
        for px in x0..x1 {
            let d = ((px as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt();
            let outer = (r_outer + 0.5 - d).clamp(0.0, 1.0);
            let inner = (d - (r_inner - 0.5)).clamp(0.0, 1.0);
            let cov = outer.min(inner);
            if cov > 0.0 {
                blend_at(img, px, py, color, alpha * cov);
            }
        }
    }
}

pub fn fill_line(
    img: &mut RgbaImage,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    thickness: f32,
    color: Rgb,
    alpha: f32,
) {
    if thickness <= 0.0 || alpha <= 0.0 {
        return;
    }
    let half = thickness * 0.5;
    let min_x = (x0.min(x1) - half - 1.0).floor().max(0.0) as u32;
    let min_y = (y0.min(y1) - half - 1.0).floor().max(0.0) as u32;
    let max_x = (x0.max(x1) + half + 1.0)
        .ceil()
        .min(img.width() as f32)
        .max(0.0) as u32;
    let max_y = (y0.max(y1) + half + 1.0)
        .ceil()
        .min(img.height() as f32)
        .max(0.0) as u32;
    let vx = x1 - x0;
    let vy = y1 - y0;
    let len2 = vx * vx + vy * vy;
    for py in min_y..max_y {
        for px in min_x..max_x {
            let qx = px as f32 + 0.5;
            let qy = py as f32 + 0.5;
            let t = if len2 <= 1e-6 {
                0.0
            } else {
                (((qx - x0) * vx + (qy - y0) * vy) / len2).clamp(0.0, 1.0)
            };
            let cx = x0 + vx * t;
            let cy = y0 + vy * t;
            let d = ((qx - cx).powi(2) + (qy - cy).powi(2)).sqrt();
            let cov = (half + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_at(img, px, py, color, alpha * cov);
            }
        }
    }
}

pub fn chevron(
    img: &mut RgbaImage,
    cx: f32,
    cy: f32,
    size: f32,
    left: bool,
    thickness: f32,
    color: Rgb,
) {
    let dir = if left { -1.0 } else { 1.0 };
    let tip_x = cx - dir * size * 0.38;
    let back_x = cx + dir * size * 0.42;
    fill_line(
        img,
        tip_x,
        cy - size * 0.72,
        back_x,
        cy,
        thickness,
        color,
        0.95,
    );
    fill_line(
        img,
        tip_x,
        cy + size * 0.72,
        back_x,
        cy,
        thickness,
        color,
        0.95,
    );
}

pub fn chevron_up(img: &mut RgbaImage, cx: f32, cy: f32, size: f32, thickness: f32, color: Rgb) {
    fill_line(
        img,
        cx - size * 0.7,
        cy + size * 0.35,
        cx,
        cy - size * 0.4,
        thickness,
        color,
        0.95,
    );
    fill_line(
        img,
        cx + size * 0.7,
        cy + size * 0.35,
        cx,
        cy - size * 0.4,
        thickness,
        color,
        0.95,
    );
}

pub fn chevron_down(img: &mut RgbaImage, cx: f32, cy: f32, size: f32, thickness: f32, color: Rgb) {
    fill_line(
        img,
        cx - size * 0.7,
        cy - size * 0.3,
        cx,
        cy + size * 0.4,
        thickness,
        color,
        0.95,
    );
    fill_line(
        img,
        cx + size * 0.7,
        cy - size * 0.3,
        cx,
        cy + size * 0.4,
        thickness,
        color,
        0.95,
    );
}

pub fn reload(img: &mut RgbaImage, cx: f32, cy: f32, r: f32, thickness: f32, color: Rgb, bg: Rgb) {
    fill_ring(img, cx, cy, r, (r - thickness).max(0.6), color, 0.95);
    // Open the ring at the top-right and finish it with an arrow head.
    fill_circle(img, cx + r * 0.62, cy - r * 0.62, thickness * 1.15, bg, 1.0);
    let ax = cx + r * 0.15;
    let ay = cy - r * 0.95;
    fill_line(
        img,
        ax,
        ay,
        ax + r * 0.7,
        ay + r * 0.15,
        thickness,
        color,
        0.95,
    );
    fill_line(
        img,
        ax + r * 0.7,
        ay + r * 0.15,
        ax + r * 0.28,
        ay + r * 0.62,
        thickness,
        color,
        0.95,
    );
}

pub fn lock(img: &mut RgbaImage, cx: f32, cy: f32, s: f32, color: Rgb) {
    fill_ring(img, cx, cy - 2.1 * s, 3.1 * s, 1.8 * s, color, 0.95);
    fill_round_rect(
        img,
        cx - 4.2 * s,
        cy - 0.6 * s,
        8.4 * s,
        6.4 * s,
        1.3 * s,
        color,
        0.95,
    );
}

pub fn search(img: &mut RgbaImage, cx: f32, cy: f32, r: f32, thickness: f32, color: Rgb) {
    fill_ring(
        img,
        cx - r * 0.12,
        cy - r * 0.12,
        r * 0.72,
        (r * 0.72 - thickness).max(0.4),
        color,
        0.95,
    );
    fill_line(
        img,
        cx + r * 0.28,
        cy + r * 0.28,
        cx + r * 0.78,
        cy + r * 0.78,
        thickness,
        color,
        0.95,
    );
}

pub fn plus(img: &mut RgbaImage, cx: f32, cy: f32, half: f32, thickness: f32, color: Rgb) {
    fill_line(img, cx - half, cy, cx + half, cy, thickness, color, 0.95);
    fill_line(img, cx, cy - half, cx, cy + half, thickness, color, 0.95);
}

pub fn close_x(
    img: &mut RgbaImage,
    cx: f32,
    cy: f32,
    half: f32,
    thickness: f32,
    color: Rgb,
    alpha: f32,
) {
    fill_line(
        img,
        cx - half,
        cy - half,
        cx + half,
        cy + half,
        thickness,
        color,
        alpha,
    );
    fill_line(
        img,
        cx - half,
        cy + half,
        cx + half,
        cy - half,
        thickness,
        color,
        alpha,
    );
}

pub fn hamburger(img: &mut RgbaImage, cx: f32, cy: f32, half: f32, thickness: f32, color: Rgb) {
    for j in -1..=1 {
        let yy = cy + j as f32 * half * 0.72;
        fill_line(img, cx - half, yy, cx + half, yy, thickness, color, 0.95);
    }
}

pub fn dots_v(img: &mut RgbaImage, cx: f32, cy: f32, gap: f32, r: f32, color: Rgb) {
    for j in -1..=1 {
        fill_circle(img, cx, cy + j as f32 * gap, r, color, 0.95);
    }
}

pub fn dots_h(img: &mut RgbaImage, cx: f32, cy: f32, gap: f32, r: f32, color: Rgb) {
    for j in -1..=1 {
        fill_circle(img, cx + j as f32 * gap, cy, r, color, 0.95);
    }
}

pub fn star(img: &mut RgbaImage, cx: f32, cy: f32, r: f32, thickness: f32, color: Rgb) {
    let mut pts = [(0.0f32, 0.0f32); 5];
    for (i, p) in pts.iter_mut().enumerate() {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
        *p = (cx + r * ang.cos(), cy + r * ang.sin());
    }
    for i in 0..5 {
        let a = pts[i];
        let b = pts[(i + 2) % 5];
        fill_line(img, a.0, a.1, b.0, b.1, thickness, color, 0.9);
    }
}

pub fn home(img: &mut RgbaImage, cx: f32, cy: f32, s: f32, thickness: f32, color: Rgb) {
    fill_line(
        img,
        cx - 6.0 * s,
        cy,
        cx,
        cy - 5.5 * s,
        thickness,
        color,
        0.95,
    );
    fill_line(
        img,
        cx,
        cy - 5.5 * s,
        cx + 6.0 * s,
        cy,
        thickness,
        color,
        0.95,
    );
    fill_line(
        img,
        cx - 4.4 * s,
        cy - 0.4 * s,
        cx - 4.4 * s,
        cy + 5.2 * s,
        thickness,
        color,
        0.95,
    );
    fill_line(
        img,
        cx + 4.4 * s,
        cy - 0.4 * s,
        cx + 4.4 * s,
        cy + 5.2 * s,
        thickness,
        color,
        0.95,
    );
    fill_line(
        img,
        cx - 4.4 * s,
        cy + 5.2 * s,
        cx + 4.4 * s,
        cy + 5.2 * s,
        thickness,
        color,
        0.95,
    );
}

pub fn folder(img: &mut RgbaImage, cx: f32, cy: f32, s: f32, color: Rgb) {
    fill_round_rect(
        img,
        cx - 7.0 * s,
        cy - 3.2 * s,
        14.0 * s,
        9.2 * s,
        1.6 * s,
        color,
        0.95,
    );
    fill_round_rect(
        img,
        cx - 7.0 * s,
        cy - 5.6 * s,
        6.2 * s,
        3.4 * s,
        1.2 * s,
        color,
        0.95,
    );
}

pub fn shield(img: &mut RgbaImage, cx: f32, cy: f32, s: f32, color: Rgb) {
    let th = (1.35 * s).max(1.0);
    fill_line(
        img,
        cx - 5.2 * s,
        cy - 4.6 * s,
        cx,
        cy - 6.2 * s,
        th,
        color,
        0.95,
    );
    fill_line(
        img,
        cx,
        cy - 6.2 * s,
        cx + 5.2 * s,
        cy - 4.6 * s,
        th,
        color,
        0.95,
    );
    fill_line(
        img,
        cx - 5.2 * s,
        cy - 4.6 * s,
        cx - 4.4 * s,
        cy + 1.4 * s,
        th,
        color,
        0.95,
    );
    fill_line(
        img,
        cx + 5.2 * s,
        cy - 4.6 * s,
        cx + 4.4 * s,
        cy + 1.4 * s,
        th,
        color,
        0.95,
    );
    fill_line(
        img,
        cx - 4.4 * s,
        cy + 1.4 * s,
        cx,
        cy + 6.0 * s,
        th,
        color,
        0.95,
    );
    fill_line(
        img,
        cx + 4.4 * s,
        cy + 1.4 * s,
        cx,
        cy + 6.0 * s,
        th,
        color,
        0.95,
    );
}

pub fn profile(img: &mut RgbaImage, cx: f32, cy: f32, r: f32, fill: Rgb, detail: Rgb) {
    fill_circle(img, cx, cy, r, fill, 1.0);
    fill_circle(img, cx, cy - r * 0.22, r * 0.32, detail, 0.95);
    fill_circle(img, cx, cy + r * 0.48, r * 0.46, detail, 0.95);
}

pub fn caption_min(img: &mut RgbaImage, cx: f32, cy: f32, s: f32, color: Rgb) {
    fill_line(
        img,
        cx - 5.0 * s,
        cy,
        cx + 5.0 * s,
        cy,
        (1.15 * s).max(1.0),
        color,
        0.92,
    );
}

pub fn caption_max(img: &mut RgbaImage, cx: f32, cy: f32, s: f32, color: Rgb) {
    let half = 4.4 * s;
    let t = (1.1 * s).max(1.0);
    stroke_round_rect(
        img,
        cx - half,
        cy - half,
        half * 2.0,
        half * 2.0,
        0.6 * s,
        t,
        color,
        0.92,
    );
}

pub fn caption_close(img: &mut RgbaImage, cx: f32, cy: f32, s: f32, color: Rgb) {
    close_x(img, cx, cy, 4.5 * s, (1.2 * s).max(1.0), color, 0.95);
}

pub fn traffic_lights(img: &mut RgbaImage, cy: f32, s: f32) {
    let r = 6.0 * s;
    let gap = 20.0 * s;
    let x0 = 16.0 * s + r;
    let colors: [Rgb; 3] = [[255, 95, 87], [254, 188, 46], [40, 200, 64]];
    for (i, c) in colors.into_iter().enumerate() {
        fill_circle(img, x0 + i as f32 * gap, cy, r, c, 1.0);
    }
}

pub fn luminance(c: Rgb) -> f32 {
    (0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32) / 255.0
}

pub fn on_color(bg: Rgb) -> Rgb {
    if luminance(bg) < 0.55 {
        [236, 240, 246]
    } else {
        [32, 33, 36]
    }
}

fn round_rect_distance(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.clamp(0.0, w.min(h) * 0.5);
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let qx = (px - cx).abs() - (w * 0.5 - r);
    let qy = (py - cy).abs() - (h * 0.5 - r);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let inside = qx.max(qy).min(0.0);
    outside + inside - r
}

fn round_rect_coverage(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    (0.5 - round_rect_distance(px, py, x, y, w, h, r)).clamp(0.0, 1.0)
}

pub fn blend_at(img: &mut RgbaImage, x: u32, y: u32, src: Rgb, a: f32) {
    let sa = a.clamp(0.0, 1.0);
    if sa <= 0.0 || x >= img.width() || y >= img.height() {
        return;
    }
    let dst: &mut Rgba<u8> = img.get_pixel_mut(x, y);
    if sa >= 1.0 {
        *dst = Rgba([src[0], src[1], src[2], 255]);
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    if oa <= 0.0 {
        *dst = Rgba([0, 0, 0, 0]);
        return;
    }
    let mut out = [0u8; 3];
    for i in 0..3 {
        let sc = src[i] as f32;
        let dc = dst[i] as f32;
        out[i] = ((sc * sa + dc * da * (1.0 - sa)) / oa)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    *dst = Rgba([
        out[0],
        out[1],
        out[2],
        (oa * 255.0).round().clamp(0.0, 255.0) as u8,
    ]);
}
