//! Movable text labels painted onto the final styled canvas.
//!
//! Labels live in composed-image space, after crop, highlights, and styling, so
//! a caption can sit on the screenshot or on the padding around it. Positions
//! are stored as fractions of the canvas so they stay in place when crop,
//! output size, or padding changes. Each label keeps its own text, font, size,
//! weight, colour, opacity, plate colour, plate opacity, and optional box size.

use std::sync::OnceLock;

use fontdue::{Font, FontSettings};
use image::{Rgba, RgbaImage};

use crate::chrome;
use crate::decor::Rgb;

pub const MIN_SIZE: u32 = 10;
pub const MAX_SIZE: u32 = 96;
pub const DEFAULT_SIZE: u32 = 28;
pub const MIN_OPACITY: u32 = 20;
pub const MAX_OPACITY: u32 = 100;
pub const DEFAULT_OPACITY: u32 = 100;
pub const MIN_PLATE_OPACITY: u32 = 0;
pub const MAX_PLATE_OPACITY: u32 = 100;
pub const DEFAULT_PLATE_OPACITY: u32 = 78;
pub const MAX_CHARS: usize = 240;
pub const MAX_LINES: usize = 8;
pub const MIN_BOX: f32 = 16.0;
const PLATE_PAD_X: f32 = 8.0;
const PLATE_PAD_Y: f32 = 5.0;
const LINE_GAP: f32 = 1.28;

pub struct ColorPreset {
    pub name: &'static str,
    pub color: Rgb,
}

pub const COLOR_PRESETS: [ColorPreset; 8] = [
    ColorPreset {
        name: "White",
        color: [255, 255, 255],
    },
    ColorPreset {
        name: "Black",
        color: [16, 18, 22],
    },
    ColorPreset {
        name: "Ember",
        color: [240, 122, 63],
    },
    ColorPreset {
        name: "Gold",
        color: [244, 185, 66],
    },
    ColorPreset {
        name: "Rose",
        color: [244, 63, 94],
    },
    ColorPreset {
        name: "Cyan",
        color: [92, 200, 245],
    },
    ColorPreset {
        name: "Green",
        color: [82, 214, 142],
    },
    ColorPreset {
        name: "Violet",
        color: [124, 92, 252],
    },
];

pub const PLATE_COLOR_PRESETS: [ColorPreset; 9] = [
    ColorPreset {
        name: "Dark",
        color: [12, 14, 19],
    },
    ColorPreset {
        name: "White",
        color: [255, 255, 255],
    },
    ColorPreset {
        name: "Black",
        color: [16, 18, 22],
    },
    ColorPreset {
        name: "Ember",
        color: [240, 122, 63],
    },
    ColorPreset {
        name: "Gold",
        color: [244, 185, 66],
    },
    ColorPreset {
        name: "Rose",
        color: [244, 63, 94],
    },
    ColorPreset {
        name: "Cyan",
        color: [92, 200, 245],
    },
    ColorPreset {
        name: "Green",
        color: [82, 214, 142],
    },
    ColorPreset {
        name: "Violet",
        color: [124, 92, 252],
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelFont {
    Sans,
    Mono,
    Classic,
}

impl LabelFont {
    pub fn label(self) -> &'static str {
        match self {
            LabelFont::Sans => "Sans",
            LabelFont::Mono => "Mono",
            LabelFont::Classic => "Classic",
        }
    }

    pub const ALL: [LabelFont; 3] = [LabelFont::Sans, LabelFont::Mono, LabelFont::Classic];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelWeight {
    Regular,
    Medium,
    Semibold,
    Bold,
}

impl LabelWeight {
    pub fn label(self) -> &'static str {
        match self {
            LabelWeight::Regular => "Regular",
            LabelWeight::Medium => "Medium",
            LabelWeight::Semibold => "Semibold",
            LabelWeight::Bold => "Bold",
        }
    }

    pub const ALL: [LabelWeight; 4] = [
        LabelWeight::Regular,
        LabelWeight::Medium,
        LabelWeight::Semibold,
        LabelWeight::Bold,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelStyle {
    pub color: Rgb,
    pub size: u32,
    pub opacity: u32,
    pub font: LabelFont,
    pub weight: LabelWeight,
    pub plate: bool,
    pub plate_color: Rgb,
    pub plate_opacity: u32,
}

impl Default for LabelStyle {
    fn default() -> Self {
        Self {
            color: COLOR_PRESETS[0].color,
            size: DEFAULT_SIZE,
            opacity: DEFAULT_OPACITY,
            font: LabelFont::Sans,
            weight: LabelWeight::Semibold,
            plate: true,
            plate_color: [12, 14, 19],
            plate_opacity: DEFAULT_PLATE_OPACITY,
        }
    }
}

impl LabelStyle {
    pub fn clamped(self) -> Self {
        Self {
            color: self.color,
            size: self.size.clamp(MIN_SIZE, MAX_SIZE),
            opacity: self.opacity.clamp(MIN_OPACITY, MAX_OPACITY),
            font: self.font,
            weight: self.weight,
            plate: self.plate,
            plate_color: self.plate_color,
            plate_opacity: self
                .plate_opacity
                .clamp(MIN_PLATE_OPACITY, MAX_PLATE_OPACITY),
        }
    }

    pub fn alpha(self) -> f32 {
        self.clamped().opacity as f32 / 100.0
    }

    pub fn plate_alpha(self) -> f32 {
        self.clamped().plate_opacity as f32 / 100.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextLabel {
    pub text: String,
    /// Top-left of the label box as a fraction of canvas width and height.
    pub nx: f32,
    pub ny: f32,
    pub style: LabelStyle,
    /// Explicit plate width in composed pixels. Zero fits the text.
    pub box_w: f32,
    /// Explicit plate height in composed pixels. Zero fits the text.
    pub box_h: f32,
}

impl TextLabel {
    pub fn new(text: impl Into<String>, nx: f32, ny: f32, style: LabelStyle) -> Self {
        let mut label = Self {
            text: text.into(),
            nx,
            ny,
            style: style.clamped(),
            box_w: 0.0,
            box_h: 0.0,
        };
        clamp_text(&mut label.text);
        label.nx = label.nx.clamp(0.0, 1.0);
        label.ny = label.ny.clamp(0.0, 1.0);
        label
    }

    pub fn pixel_origin(&self, canvas_w: u32, canvas_h: u32) -> (f32, f32) {
        (
            self.nx.clamp(0.0, 1.0) * canvas_w.max(1) as f32,
            self.ny.clamp(0.0, 1.0) * canvas_h.max(1) as f32,
        )
    }

    pub fn fitted_size(&self) -> (f32, f32) {
        let (mw, mh) = measure(&self.text, self.style);
        let w = if self.box_w > 0.0 {
            self.box_w.max(mw)
        } else {
            mw
        };
        let h = if self.box_h > 0.0 {
            self.box_h.max(mh)
        } else {
            mh
        };
        (w, h)
    }

    pub fn bounds(&self, canvas_w: u32, canvas_h: u32) -> (f32, f32, f32, f32) {
        let (w, h) = self.fitted_size();
        let (mut x, mut y) = self.pixel_origin(canvas_w, canvas_h);
        clamp_origin(&mut x, &mut y, w, h, canvas_w, canvas_h);
        (x, y, x + w, y + h)
    }

    pub fn set_pixel_origin(&mut self, x: f32, y: f32, canvas_w: u32, canvas_h: u32) {
        let (w, h) = self.fitted_size();
        let mut x = x;
        let mut y = y;
        clamp_origin(&mut x, &mut y, w, h, canvas_w, canvas_h);
        self.nx = (x / canvas_w.max(1) as f32).clamp(0.0, 1.0);
        self.ny = (y / canvas_h.max(1) as f32).clamp(0.0, 1.0);
    }

    pub fn fit_box(&mut self) {
        self.box_w = 0.0;
        self.box_h = 0.0;
    }

    /// Resize the caption into `next` bounds, scaling type with the box.
    pub fn set_bounds(&mut self, next: (f32, f32, f32, f32), canvas_w: u32, canvas_h: u32) {
        let (x0, y0, x1, y1) = (
            next.0.min(next.2),
            next.1.min(next.3),
            next.0.max(next.2),
            next.1.max(next.3),
        );
        let (old_w, old_h) = self.fitted_size();
        let new_w = (x1 - x0).max(MIN_BOX);
        let new_h = (y1 - y0).max(MIN_BOX);
        let scale_x = new_w / old_w.max(1.0);
        let scale_y = new_h / old_h.max(1.0);
        let scale = if (scale_x - 1.0).abs() >= (scale_y - 1.0).abs() {
            scale_x
        } else {
            scale_y
        };
        let size = ((self.style.size as f32) * scale)
            .round()
            .clamp(MIN_SIZE as f32, MAX_SIZE as f32) as u32;
        self.style.size = size;
        self.style = self.style.clamped();
        let (mw, mh) = measure(&self.text, self.style);
        self.box_w = new_w.max(mw);
        self.box_h = new_h.max(mh);
        self.set_pixel_origin(x0, y0, canvas_w, canvas_h);
    }

    pub fn translate(&mut self, dx: f32, dy: f32, canvas_w: u32, canvas_h: u32) {
        let (x, y, _, _) = self.bounds(canvas_w, canvas_h);
        self.set_pixel_origin(x + dx, y + dy, canvas_w, canvas_h);
    }

    pub fn hit_test(&self, x: f32, y: f32, canvas_w: u32, canvas_h: u32, slop: f32) -> bool {
        if self.text.trim().is_empty() {
            return false;
        }
        let slop = slop.max(0.0);
        let (x0, y0, x1, y1) = self.bounds(canvas_w, canvas_h);
        x >= x0 - slop && x <= x1 + slop && y >= y0 - slop && y <= y1 + slop
    }
}

/// Topmost label under `(x, y)`, searching from the last painted label.
pub fn hit_label(
    labels: &[TextLabel],
    x: f32,
    y: f32,
    canvas_w: u32,
    canvas_h: u32,
    slop: f32,
) -> Option<usize> {
    labels
        .iter()
        .enumerate()
        .rev()
        .find(|(_, label)| label.hit_test(x, y, canvas_w, canvas_h, slop))
        .map(|(index, _)| index)
}

pub fn clamp_text(text: &mut String) {
    let mut kept = String::new();
    let mut lines = 1usize;
    for ch in text.chars() {
        if kept.chars().count() >= MAX_CHARS {
            break;
        }
        if ch == '\n' {
            if lines >= MAX_LINES {
                continue;
            }
            lines += 1;
            kept.push('\n');
            continue;
        }
        if ch.is_control() {
            continue;
        }
        kept.push(ch);
    }
    *text = kept;
}

/// Width and height of `text` in composed pixels, including the plate.
pub fn measure(text: &str, style: LabelStyle) -> (f32, f32) {
    let style = style.clamped();
    let px = style.size as f32;
    let lines = text_lines(text);
    let mut width: f32 = 0.0;
    for line in &lines {
        width = width.max(line_width(line, px, style.font, style.weight));
    }
    let height = lines.len() as f32 * px * LINE_GAP;
    if style.plate {
        (width + PLATE_PAD_X * 2.0, height + PLATE_PAD_Y * 2.0)
    } else {
        (width.max(px * 0.4), height.max(px))
    }
}

/// Paint every label onto `img`, which must already be the styled canvas.
pub fn apply(img: &mut RgbaImage, labels: &[TextLabel]) {
    if img.width() == 0 || img.height() == 0 || labels.is_empty() {
        return;
    }
    for label in labels {
        paint_label(img, label);
    }
}

fn paint_label(img: &mut RgbaImage, label: &TextLabel) {
    if label.text.trim().is_empty() {
        return;
    }
    let style = label.style.clamped();
    let (x, y, x1, y1) = label.bounds(img.width(), img.height());
    let alpha = style.alpha();
    let plate_alpha = style.plate_alpha();
    if style.plate && plate_alpha > 0.0 {
        chrome::fill_round_rect(
            img,
            x,
            y,
            (x1 - x).max(1.0),
            (y1 - y).max(1.0),
            6.0,
            style.plate_color,
            plate_alpha,
        );
    }
    let px = style.size as f32;
    let inset_x = if style.plate { PLATE_PAD_X } else { 0.0 };
    let inset_y = if style.plate { PLATE_PAD_Y } else { 0.0 };
    let (text_w, text_h) = measure(&label.text, style);
    let box_w = (x1 - x).max(1.0);
    let box_h = (y1 - y).max(1.0);
    let text_x = x + ((box_w - text_w) * 0.5).max(0.0);
    let text_y = y + ((box_h - text_h) * 0.5).max(0.0);
    let mut baseline = text_y + inset_y + px * 0.92;
    for line in text_lines(&label.text) {
        let line_w = line_width(line, px, style.font, style.weight);
        let content_w = (text_w - inset_x * 2.0).max(0.0);
        let line_x = text_x + inset_x + ((content_w - line_w) * 0.5).max(0.0);
        draw_line(
            img,
            line_x,
            baseline,
            line,
            px,
            style.color,
            alpha,
            style.font,
            style.weight,
        );
        baseline += px * LINE_GAP;
    }
}

fn text_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        vec![""]
    } else {
        text.split('\n').collect()
    }
}

fn line_width(text: &str, px: f32, font: LabelFont, weight: LabelWeight) -> f32 {
    let face = face(font, weight);
    text.chars()
        .map(|ch| face.metrics(ch, px).advance_width)
        .sum()
}

fn draw_line(
    img: &mut RgbaImage,
    x: f32,
    baseline: f32,
    text: &str,
    px: f32,
    color: Rgb,
    alpha: f32,
    font: LabelFont,
    weight: LabelWeight,
) {
    if text.is_empty() || px < 4.0 || alpha <= 0.0 {
        return;
    }
    let face = face(font, weight);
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
}

fn clamp_origin(x: &mut f32, y: &mut f32, w: f32, h: f32, canvas_w: u32, canvas_h: u32) {
    let max_x = (canvas_w as f32 - w).max(0.0);
    let max_y = (canvas_h as f32 - h).max(0.0);
    *x = x.clamp(0.0, max_x);
    *y = y.clamp(0.0, max_y);
}

struct FontSet {
    sans: Font,
    sans_medium: Font,
    sans_semibold: Font,
    sans_bold: Font,
    mono: Font,
    classic: Font,
    classic_bold: Font,
}

fn fonts() -> &'static FontSet {
    static FONTS: OnceLock<FontSet> = OnceLock::new();
    FONTS.get_or_init(|| {
        let load = |bytes: &'static [u8]| {
            Font::from_bytes(bytes, FontSettings::default()).expect("bundled label font")
        };
        FontSet {
            sans: load(include_bytes!("../assets/fonts/NotoSans-Regular.ttf")),
            sans_medium: load(include_bytes!("../assets/fonts/NotoSans-Medium.ttf")),
            sans_semibold: load(include_bytes!("../assets/fonts/NotoSans-SemiBold.ttf")),
            sans_bold: load(include_bytes!("../assets/fonts/NotoSans-Bold.ttf")),
            mono: load(include_bytes!("../assets/fonts/NotoSansMono-Regular.ttf")),
            classic: load(include_bytes!("../assets/fonts/LiberationSans-Regular.ttf")),
            classic_bold: load(include_bytes!("../assets/fonts/LiberationSans-Bold.ttf")),
        }
    })
}

fn face(font: LabelFont, weight: LabelWeight) -> &'static Font {
    let set = fonts();
    match (font, weight) {
        (LabelFont::Mono, _) => &set.mono,
        (LabelFont::Sans, LabelWeight::Regular) => &set.sans,
        (LabelFont::Sans, LabelWeight::Medium) => &set.sans_medium,
        (LabelFont::Sans, LabelWeight::Semibold) => &set.sans_semibold,
        (LabelFont::Sans, LabelWeight::Bold) => &set.sans_bold,
        (LabelFont::Classic, LabelWeight::Regular) => &set.classic,
        (LabelFont::Classic, _) => &set.classic_bold,
    }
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

fn blend_at(img: &mut RgbaImage, x: u32, y: u32, src: Rgb, a: f32) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(w: u32, h: u32, color: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba(color))
    }

    #[test]
    fn clamp_text_keeps_newlines_and_drops_controls() {
        let mut text = "Hello\nWorld\u{0007}!".to_owned();
        clamp_text(&mut text);
        assert_eq!(text, "Hello\nWorld!");
        let mut long = "a".repeat(MAX_CHARS + 20);
        clamp_text(&mut long);
        assert_eq!(long.chars().count(), MAX_CHARS);
    }

    #[test]
    fn measure_grows_with_plate_and_size() {
        let plain = LabelStyle {
            plate: false,
            size: 20,
            ..LabelStyle::default()
        };
        let plated = LabelStyle {
            plate: true,
            size: 20,
            ..LabelStyle::default()
        };
        let (pw, ph) = measure("Hi", plain);
        let (tw, th) = measure("Hi", plated);
        assert!(tw > pw && th > ph);
        let (bw, bh) = measure("Hi", LabelStyle { size: 40, ..plain });
        assert!(bw > pw && bh > ph);
    }

    #[test]
    fn apply_paints_text_onto_the_canvas() {
        let mut img = canvas(160, 80, [255, 255, 255, 255]);
        let label = TextLabel::new(
            "Hi",
            0.2,
            0.3,
            LabelStyle {
                color: [220, 30, 30],
                size: 28,
                plate: false,
                ..LabelStyle::default()
            },
        );
        apply(&mut img, &[label]);
        let painted = img
            .pixels()
            .any(|px| px[0] > 160 && px[1] < 80 && px[2] < 80);
        assert!(painted, "expected red caption pixels on the canvas");
        assert_eq!(*img.get_pixel(2, 2), Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn apply_can_paint_on_padding_pixels() {
        let mut img = canvas(200, 120, [20, 40, 80, 255]);
        let label = TextLabel::new(
            "Pad",
            0.02,
            0.04,
            LabelStyle {
                color: [255, 255, 255],
                size: 22,
                plate: false,
                ..LabelStyle::default()
            },
        );
        apply(&mut img, std::slice::from_ref(&label));
        let (x0, y0, x1, y1) = label.bounds(200, 120);
        assert!(x0 < 20.0 && y0 < 20.0, "label should sit in the padding");
        let mut found = false;
        for y in y0.floor() as u32..(y1.ceil() as u32).min(120) {
            for x in x0.floor() as u32..(x1.ceil() as u32).min(200) {
                let px = img.get_pixel(x, y);
                if px[0] > 200 && px[1] > 200 && px[2] > 200 {
                    found = true;
                }
            }
        }
        assert!(found, "expected white caption pixels in the padding");
    }

    #[test]
    fn translate_moves_a_label_and_stops_at_the_canvas_edge() {
        let mut label = TextLabel::new("Move", 0.1, 0.1, LabelStyle::default());
        label.translate(40.0, 20.0, 200, 100);
        let (x, y, _, _) = label.bounds(200, 100);
        assert!(x > 20.0 && y > 10.0);
        label.translate(400.0, 400.0, 200, 100);
        let (x, y, x1, y1) = label.bounds(200, 100);
        assert!(x1 <= 200.01 && y1 <= 100.01);
        assert!(x >= 0.0 && y >= 0.0);
        label.translate(-400.0, -400.0, 200, 100);
        let (x, y, _, _) = label.bounds(200, 100);
        assert!(x.abs() < 0.01 && y.abs() < 0.01);
    }

    #[test]
    fn hit_label_prefers_the_topmost_caption() {
        let labels = [
            TextLabel::new("Back", 0.1, 0.1, LabelStyle::default()),
            TextLabel::new("Front", 0.12, 0.12, LabelStyle::default()),
        ];
        let (x0, y0, x1, y1) = labels[1].bounds(240, 120);
        let hit = hit_label(&labels, (x0 + x1) * 0.5, (y0 + y1) * 0.5, 240, 120, 2.0);
        assert_eq!(hit, Some(1));
        assert_eq!(hit_label(&labels, 230.0, 110.0, 240, 120, 1.0), None);
    }

    #[test]
    fn empty_text_is_not_painted_or_hit() {
        let mut img = canvas(80, 40, [255, 255, 255, 255]);
        let label = TextLabel::new("   ", 0.2, 0.2, LabelStyle::default());
        apply(&mut img, std::slice::from_ref(&label));
        assert_eq!(*img.get_pixel(20, 12), Rgba([255, 255, 255, 255]));
        assert!(!label.hit_test(20.0, 12.0, 80, 40, 4.0));
    }

    #[test]
    fn classic_font_measures_and_paints() {
        let sans = LabelStyle {
            font: LabelFont::Sans,
            plate: false,
            size: 24,
            ..LabelStyle::default()
        };
        let classic = LabelStyle {
            font: LabelFont::Classic,
            ..sans
        };
        let (sw, _) = measure("Hello", sans);
        let (cw, _) = measure("Hello", classic);
        assert!(sw > 10.0 && cw > 10.0);
        let mut img = canvas(160, 60, [255, 255, 255, 255]);
        let label = TextLabel::new(
            "Hi",
            0.2,
            0.2,
            LabelStyle {
                color: [20, 80, 220],
                font: LabelFont::Classic,
                plate: false,
                size: 28,
                ..LabelStyle::default()
            },
        );
        apply(&mut img, std::slice::from_ref(&label));
        let painted = img.pixels().any(|px| px[2] > 160 && px[0] < 80);
        assert!(painted, "expected classic caption pixels");
    }

    #[test]
    fn plate_opacity_zero_leaves_the_background() {
        let mut img = canvas(120, 60, [255, 255, 255, 255]);
        let label = TextLabel::new(
            "Hi",
            0.2,
            0.25,
            LabelStyle {
                color: [220, 30, 30],
                plate: true,
                plate_color: [0, 0, 0],
                plate_opacity: 0,
                size: 24,
                ..LabelStyle::default()
            },
        );
        apply(&mut img, std::slice::from_ref(&label));
        let (x0, y0, _, _) = label.bounds(120, 60);
        let plate_px = img.get_pixel(x0.round() as u32 + 1, y0.round() as u32 + 1);
        assert!(
            plate_px[0] > 240 && plate_px[1] > 240 && plate_px[2] > 240,
            "transparent plate should leave the canvas: {plate_px:?}"
        );
    }

    #[test]
    fn set_bounds_scales_type_and_grows_the_box() {
        let mut label = TextLabel::new("Grow", 0.1, 0.1, LabelStyle::default());
        let (x0, y0, x1, y1) = label.bounds(240, 120);
        let start_size = label.style.size;
        label.set_bounds(
            (x0, y0, x0 + (x1 - x0) * 1.5, y0 + (y1 - y0) * 1.5),
            240,
            120,
        );
        let (nx0, ny0, nx1, ny1) = label.bounds(240, 120);
        assert!(nx1 - nx0 > x1 - x0);
        assert!(ny1 - ny0 > y1 - y0);
        assert!(label.style.size > start_size);
        assert!(label.box_w > 0.0 && label.box_h > 0.0);
    }

    #[test]
    fn plate_colour_paints_behind_the_caption() {
        let mut img = canvas(120, 60, [255, 255, 255, 255]);
        let label = TextLabel::new(
            "Hi",
            0.2,
            0.25,
            LabelStyle {
                color: [255, 255, 255],
                plate: true,
                plate_color: [240, 122, 63],
                plate_opacity: 100,
                size: 24,
                ..LabelStyle::default()
            },
        );
        apply(&mut img, std::slice::from_ref(&label));
        let (x0, y0, x1, _) = label.bounds(120, 60);
        let plate_px = img.get_pixel(((x0 + x1) * 0.5).round() as u32, (y0 + 3.0).round() as u32);
        assert!(
            plate_px[0] > 180 && plate_px[1] > 80 && plate_px[1] < 160 && plate_px[2] < 90,
            "expected ember plate pixels: {plate_px:?}"
        );
    }
}
