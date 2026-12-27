//! Screenshot styling: background padding, solid/gradient colours, rounded
//! screenshot corners, a border around the capture, browser window mockup
//! chrome, file-manager window mockup chrome, and a soft drop shadow.
//!
//! Styling is applied after the crop + resize pass on the native master, so it
//! never resamples the screenshot itself. Padding, border and shadow margin are
//! added around the image; rounded corners, borders and shadows are composited
//! with anti-aliased coverage. A transparent background preserves alpha in the
//! exported PNG, and a border width of zero draws no border at all.

use egui::Color32;
use image::{Rgba, RgbaImage};

use crate::browser::{self, BrowserKind, BrowserPlatform};
use crate::filemanager::{self, FileManagerKind};

pub type Rgb = [u8; 3];

pub const MAX_PAD: u32 = 160;
/// Padding applied when a solid or gradient background is chosen and the
/// padding slider is still at zero.
pub const DEFAULT_PAD: u32 = 60;
pub const MAX_RADIUS: u32 = 96;
pub const MAX_BORDER: u32 = 20;
pub const MAX_SHADOW_SIZE: u32 = 80;
pub const MAX_SHADOW_DEPTH: u32 = 64;
pub const MAX_SHADOW_ANGLE: u32 = 360;
pub const MAX_SHADOW_OPACITY: u32 = 100;

pub struct ColorPreset {
    pub name: &'static str,
    pub color: Rgb,
}

pub struct GradientPreset {
    pub name: &'static str,
    pub from: Rgb,
    pub to: Rgb,
}

pub const SOLID_PRESETS: [ColorPreset; 10] = [
    ColorPreset {
        name: "Midnight",
        color: [11, 18, 32],
    },
    ColorPreset {
        name: "Slate",
        color: [30, 41, 59],
    },
    ColorPreset {
        name: "Graphite",
        color: [39, 48, 63],
    },
    ColorPreset {
        name: "Mist",
        color: [226, 232, 240],
    },
    ColorPreset {
        name: "Paper",
        color: [247, 243, 236],
    },
    ColorPreset {
        name: "White",
        color: [255, 255, 255],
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
        name: "Violet",
        color: [124, 92, 252],
    },
];

pub const GRADIENT_PRESETS: [GradientPreset; 6] = [
    GradientPreset {
        name: "Sunset",
        from: [255, 107, 107],
        to: [255, 199, 120],
    },
    GradientPreset {
        name: "Ocean",
        from: [56, 189, 248],
        to: [29, 78, 216],
    },
    GradientPreset {
        name: "Aurora",
        from: [16, 185, 129],
        to: [99, 102, 241],
    },
    GradientPreset {
        name: "Berry",
        from: [219, 39, 119],
        to: [124, 58, 237],
    },
    GradientPreset {
        name: "Ember",
        from: [249, 115, 22],
        to: [220, 38, 38],
    },
    GradientPreset {
        name: "Mint",
        from: [52, 211, 153],
        to: [14, 165, 164],
    },
];

pub const SHADOW_PRESETS: [ColorPreset; 6] = [
    ColorPreset {
        name: "Black",
        color: [0, 0, 0],
    },
    ColorPreset {
        name: "Ink",
        color: [11, 15, 20],
    },
    ColorPreset {
        name: "Navy",
        color: [16, 32, 56],
    },
    ColorPreset {
        name: "Slate",
        color: [51, 65, 85],
    },
    ColorPreset {
        name: "Warm",
        color: [60, 36, 20],
    },
    ColorPreset {
        name: "Plum",
        color: [48, 20, 50],
    },
];

pub const BORDER_PRESETS: [ColorPreset; 8] = [
    ColorPreset {
        name: "White",
        color: [255, 255, 255],
    },
    ColorPreset {
        name: "Ink",
        color: [11, 15, 20],
    },
    ColorPreset {
        name: "Slate",
        color: [100, 116, 139],
    },
    ColorPreset {
        name: "Ember",
        color: [240, 122, 63],
    },
    ColorPreset {
        name: "Gold",
        color: [245, 185, 66],
    },
    ColorPreset {
        name: "Rose",
        color: [244, 63, 94],
    },
    ColorPreset {
        name: "Violet",
        color: [139, 92, 246],
    },
    ColorPreset {
        name: "Sky",
        color: [56, 189, 248],
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BgMode {
    Solid,
    Gradient,
    Transparent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decor {
    pub bg_mode: BgMode,
    pub solid: Rgb,
    pub grad_from: Rgb,
    pub grad_to: Rgb,
    /// Background size around the screenshot, in output pixels per side.
    pub pad: u32,
    /// Screenshot corner radius in output pixels.
    pub radius: u32,
    /// Border thickness outside the screenshot, in output pixels. Zero means
    /// no border at all (no ring and no reserved space).
    pub border_w: u32,
    pub border_color: Rgb,
    /// Drop shadow cast behind the bordered screenshot card.
    pub shadow_enabled: bool,
    pub shadow_color: Rgb,
    /// Blur / softness radius of the shadow in output pixels.
    pub shadow_size: u32,
    /// Distance the shadow is offset from the card in output pixels.
    pub shadow_depth: u32,
    /// Direction of the offset in degrees: 0° right, 90° down, 180° left, 270° up.
    pub shadow_angle: u32,
    /// Shadow opacity in percent (0–100).
    pub shadow_opacity: u32,
    /// Wrap the screenshot in a browser-window mockup frame.
    pub browser_enabled: bool,
    pub browser_kind: BrowserKind,
    /// Window chrome style (Windows, macOS or Linux controls/layout).
    pub browser_platform: BrowserPlatform,
    /// Browser chrome colour (brand default, preset or custom).
    pub browser_color: Rgb,
    /// Wrap the screenshot in a file-manager window mockup frame.
    /// Mutually exclusive with `browser_enabled`.
    pub fm_enabled: bool,
    pub fm_kind: FileManagerKind,
    /// File-manager chrome colour (app default, preset or custom).
    pub fm_color: Rgb,
    /// Streamlined file-manager frame: title/toolbar only, no sidebar or status bar.
    pub fm_minimal: bool,
    /// Show the browser address / tab header text.
    pub browser_header_enabled: bool,
    /// Editable browser header, shown in the address bar and active tab.
    pub browser_header: String,
    /// Show the file-manager title / location header text.
    pub fm_header_enabled: bool,
    /// Editable file-manager header, shown in the title and location field.
    pub fm_header: String,
}

/// Longest mockup header the preview accepts.
pub const MAX_HEADER_CHARS: usize = 64;

pub const DEFAULT_BROWSER_HEADER: &str = "example.com";
pub const DEFAULT_FM_HEADER: &str = "Documents";

/// Visible header text, or none when the header is off or blank.
pub fn visible_header(enabled: bool, text: &str) -> Option<&str> {
    if !enabled {
        return None;
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

impl Default for Decor {
    fn default() -> Self {
        Self {
            bg_mode: BgMode::Solid,
            solid: SOLID_PRESETS[1].color,
            grad_from: GRADIENT_PRESETS[0].from,
            grad_to: GRADIENT_PRESETS[0].to,
            pad: 0,
            radius: 0,
            border_w: 0,
            border_color: BORDER_PRESETS[0].color,
            shadow_enabled: false,
            shadow_color: SHADOW_PRESETS[0].color,
            shadow_size: 32,
            shadow_depth: 12,
            shadow_angle: 90,
            shadow_opacity: 40,
            browser_enabled: false,
            browser_kind: BrowserKind::Chrome,
            browser_platform: BrowserPlatform::Linux,
            browser_color: BrowserKind::Chrome.default_color(),
            fm_enabled: false,
            fm_kind: FileManagerKind::Explorer,
            fm_color: FileManagerKind::Explorer.default_color(),
            fm_minimal: false,
            browser_header_enabled: true,
            browser_header: DEFAULT_BROWSER_HEADER.to_string(),
            fm_header_enabled: true,
            fm_header: DEFAULT_FM_HEADER.to_string(),
        }
    }
}

impl Decor {
    /// Browser and file-manager mockups cannot share a screenshot.
    /// If both flags are set, neither frame is applied.
    pub fn browser_on(&self) -> bool {
        self.browser_enabled && !self.fm_enabled
    }

    /// Browser and file-manager mockups cannot share a screenshot.
    /// If both flags are set, neither frame is applied.
    pub fn fm_on(&self) -> bool {
        self.fm_enabled && !self.browser_enabled
    }

    /// Add the default background margin when a solid or gradient style is
    /// chosen and padding is still zero. A padding value the user already set
    /// is left alone, and a transparent background does not gain a margin.
    pub fn apply_default_background_padding(&mut self) {
        if self.pad == 0 && self.bg_mode != BgMode::Transparent {
            self.pad = DEFAULT_PAD;
        }
    }

    /// True when styling cannot change a single output pixel.
    pub fn is_plain(&self) -> bool {
        self.pad == 0
            && self.radius == 0
            && self.border_w == 0
            && !self.shadow_enabled
            && !self.browser_on()
            && !self.fm_on()
    }

    /// Height of the browser chrome added above the screenshot, in output
    /// pixels. Zero when the mockup is off.
    pub fn browser_chrome_height(&self, base_w: u32) -> u32 {
        if self.browser_on() {
            browser::chrome_height(self.browser_kind, base_w)
        } else {
            0
        }
    }

    /// Height of the file-manager chrome added above the screenshot.
    /// Zero when the mockup is off.
    pub fn fm_chrome_height(&self, base_w: u32) -> u32 {
        if self.fm_on() {
            self.fm_frame(base_w).top
        } else {
            0
        }
    }

    /// Sidebar, top chrome and status bar added by the file-manager mockup.
    pub fn fm_frame(&self, base_w: u32) -> filemanager::Frame {
        if self.fm_on() {
            filemanager::frame(self.fm_kind, base_w, self.fm_minimal)
        } else {
            filemanager::Frame::default()
        }
    }

    /// Extra canvas margin reserved around the card so the blurred and offset
    /// shadow is never clipped. Disabled shadows reserve nothing.
    pub fn shadow_margin(&self) -> u32 {
        if self.shadow_enabled
            && self.shadow_opacity > 0
            && (self.shadow_size > 0 || self.shadow_depth > 0)
        {
            self.shadow_size
                .saturating_add(self.shadow_depth)
                .saturating_add(1)
        } else {
            0
        }
    }

    /// Pixels added on each side by background padding, border and shadow room.
    pub fn frame(&self) -> u32 {
        self.pad
            .saturating_add(self.border_w)
            .saturating_add(self.shadow_margin())
    }

    /// Final exported dimensions for a screenshot of `base_w × base_h` pixels.
    pub fn final_size(&self, base_w: u32, base_h: u32) -> (u32, u32) {
        let frame = self.frame().saturating_mul(2);
        let fm = self.fm_frame(base_w);
        let browser_side = if self.browser_on() {
            browser::sidebar_width(self.browser_kind, base_w)
        } else {
            0
        };
        let chrome = self
            .browser_chrome_height(base_w)
            .saturating_add(self.fm_chrome_height(base_w));
        (
            base_w
                .saturating_add(fm.sidebar)
                .saturating_add(browser_side)
                .saturating_add(frame),
            base_h
                .saturating_add(chrome)
                .saturating_add(fm.bottom)
                .saturating_add(frame),
        )
    }

    /// Composite the styled output around an already cropped/resized capture.
    /// The screenshot pixels are copied 1:1; only browser chrome, padding,
    /// border, background and the rounded corner mask are added around them.
    pub fn apply(&self, base: RgbaImage) -> RgbaImage {
        if self.is_plain() {
            return base;
        }
        let bw = base.width();
        let bh = base.height();
        if bw == 0 || bh == 0 {
            return base;
        }
        let pad = self.pad;
        let border_w = self.border_w;
        let shadow_margin = self.shadow_margin();
        let off = self.frame();
        let (fw, fh) = self.final_size(bw, bh);

        // Build the card: either a file-manager frame or browser chrome around
        // the untouched screenshot. The two mockups never stack. A sidebar sits
        // beside the capture; a status bar sits below it. Neither resamples
        // the screenshot.
        let chrome_h = self.browser_chrome_height(bw);
        let fm = self.fm_frame(bw);
        let browser_side = if self.browser_on() {
            browser::sidebar_width(self.browser_kind, bw)
        } else {
            0
        };
        let left = fm.sidebar.saturating_add(browser_side);
        let total_top = chrome_h.saturating_add(fm.top);
        let card = if total_top > 0 || left > 0 || fm.bottom > 0 {
            let cw = bw.saturating_add(left);
            let ch = bh.saturating_add(total_top).saturating_add(fm.bottom);
            let mut c = RgbaImage::new(cw, ch);
            if fm.top > 0 || fm.sidebar > 0 || fm.bottom > 0 {
                filemanager::paint_chrome(
                    &mut c,
                    self.fm_kind,
                    self.fm_color,
                    bw,
                    bh,
                    self.fm_minimal,
                    visible_header(self.fm_header_enabled, &self.fm_header),
                );
            }
            if chrome_h > 0 {
                let mut browser_strip = RgbaImage::new(cw, chrome_h);
                browser::paint_chrome(
                    &mut browser_strip,
                    self.browser_kind,
                    self.browser_platform,
                    self.browser_color,
                    chrome_h,
                    visible_header(self.browser_header_enabled, &self.browser_header),
                );
                for y in 0..chrome_h {
                    for x in 0..cw {
                        c.put_pixel(x, y, *browser_strip.get_pixel(x, y));
                    }
                }
            }
            if browser_side > 0 {
                browser::paint_sidebar(
                    &mut c,
                    self.browser_kind,
                    self.browser_color,
                    total_top,
                    bh,
                    browser_side,
                );
            }
            // Screenshot sits to the right of the sidebar, below the chrome bar.
            for y in 0..bh {
                for x in 0..bw {
                    c.put_pixel(x + left, y + total_top, *base.get_pixel(x, y));
                }
            }
            c
        } else {
            base
        };
        let cw = card.width();
        let ch = card.height();

        let mut out = self.background_image(fw, fh);
        let r = self.radius.min(cw.min(ch) / 2);
        let outer_r = if r > 0 { r + border_w } else { 0 };
        let ox = pad + shadow_margin;
        let oy = pad + shadow_margin;
        let ow = cw + border_w * 2;
        let oh = ch + border_w * 2;

        // Drop shadow: soft rounded-rectangle silhouette cast behind the whole
        // screenshot + border card, painted over the background before the card.
        if shadow_margin > 0 {
            self.paint_shadow(
                &mut out,
                ox as f32,
                oy as f32,
                ow as f32,
                oh as f32,
                outer_r as f32,
            );
        }

        // Border: fill the outer rounded rectangle, skipping the interior that
        // the screenshot is about to overwrite. Width zero skips this entirely.
        if border_w > 0 {
            for y in oy..oy + oh {
                for x in ox..ox + ow {
                    if inside_safe_interior(x, y, off, cw, ch, r) {
                        continue;
                    }
                    let cov = rect_coverage(
                        x as f32 + 0.5,
                        y as f32 + 0.5,
                        ox as f32,
                        oy as f32,
                        ow as f32,
                        oh as f32,
                        outer_r as f32,
                    );
                    if cov > 0.0 {
                        blend_rgb(out.get_pixel_mut(x, y), self.border_color, cov);
                    }
                }
            }
        }

        // Card (browser mockup + screenshot) with anti-aliased rounded corners.
        let inner_r = r as f32;
        for y in off..off + ch {
            let by = y - off;
            for x in off..off + cw {
                let bx = x - off;
                let px = *card.get_pixel(bx, by);
                if inside_safe_interior(x, y, off, cw, ch, r) {
                    out.put_pixel(x, y, px);
                    continue;
                }
                let cov = rect_coverage(
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    off as f32,
                    off as f32,
                    cw as f32,
                    ch as f32,
                    inner_r,
                );
                let a = cov * (px[3] as f32 / 255.0);
                if a > 0.0 {
                    blend_rgb(out.get_pixel_mut(x, y), [px[0], px[1], px[2]], a);
                }
            }
        }
        out
    }

    /// Paint an analytic soft drop shadow for the card rectangle `(x, y, w, h)`
    /// with corner radius `r`. `shadow_size` is the blur falloff distance and
    /// `shadow_depth`/`shadow_angle` give the offset vector.
    fn paint_shadow(&self, out: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let opacity = (self.shadow_opacity.min(100) as f32) / 100.0;
        if opacity <= 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let blur = self.shadow_size as f32;
        let ang = (self.shadow_angle % 360) as f32 * std::f32::consts::PI / 180.0;
        let depth = self.shadow_depth as f32;
        let dx = depth * ang.cos();
        let dy = depth * ang.sin();
        let cx = x + w * 0.5 + dx;
        let cy = y + h * 0.5 + dy;
        let hw = w * 0.5;
        let hh = h * 0.5;
        let rr = r.clamp(0.0, hw.min(hh));
        let fw = out.width();
        let fh = out.height();
        let reach = blur + 2.0;
        let x0 = (x + dx - reach).floor().max(0.0).min(fw as f32) as u32;
        let y0 = (y + dy - reach).floor().max(0.0).min(fh as f32) as u32;
        let x1 = (x + w + dx + reach).ceil().max(0.0).min(fw as f32) as u32;
        let y1 = (y + h + dy + reach).ceil().max(0.0).min(fh as f32) as u32;
        for py_i in y0..y1 {
            let py = py_i as f32 + 0.5;
            for px_i in x0..x1 {
                let px = px_i as f32 + 0.5;
                let qx = (px - cx).abs() - (hw - rr);
                let qy = (py - cy).abs() - (hh - rr);
                let outside = qx.max(0.0).hypot(qy.max(0.0));
                let inside = qx.max(qy).min(0.0);
                let dist = outside + inside - rr;
                let cov = if blur <= 0.5 {
                    (0.5 - dist).clamp(0.0, 1.0)
                } else {
                    let t = (0.5 - dist / (2.0 * blur)).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                };
                if cov > 0.0 {
                    blend_rgb(
                        out.get_pixel_mut(px_i, py_i),
                        self.shadow_color,
                        cov * opacity,
                    );
                }
            }
        }
    }

    fn background_image(&self, w: u32, h: u32) -> RgbaImage {
        match self.bg_mode {
            BgMode::Transparent => RgbaImage::new(w, h),
            BgMode::Solid => {
                let [r, g, b] = self.solid;
                RgbaImage::from_pixel(w, h, Rgba([r, g, b, 255]))
            }
            BgMode::Gradient => {
                let mut img = RgbaImage::new(w, h);
                let wf = w.max(1) as f32;
                let hf = h.max(1) as f32;
                for y in 0..h {
                    for x in 0..w {
                        let tx = (x as f32 + 0.5) / wf;
                        let ty = (y as f32 + 0.5) / hf;
                        let t = ((tx + ty) * 0.5).clamp(0.0, 1.0);
                        let c = lerp_rgb(self.grad_from, self.grad_to, t);
                        img.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
                    }
                }
                img
            }
        }
    }
}

pub fn color32(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn hex(c: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

pub fn lerp_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2])]
}

/// Pixels in the integer interior of the rounded rectangle, where the
/// screenshot covers the full pixel and no anti-aliased edge is needed.
fn inside_safe_interior(x: u32, y: u32, off: u32, bw: u32, bh: u32, r: u32) -> bool {
    let x0 = off + r;
    let x1 = off + bw - r;
    let y0 = off + r;
    let y1 = off + bh - r;
    x >= x0 && x < x1 && y >= y0 && y < y1
}

/// Signed-distance coverage for a rounded rectangle. Returns 0 outside,
/// 1 inside, with a one-pixel anti-aliased transition around the edge.
fn rect_coverage(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let r = r.clamp(0.0, w.min(h) * 0.5);
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let qx = (px - cx).abs() - (w * 0.5 - r);
    let qy = (py - cy).abs() - (h * 0.5 - r);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let inside = qx.max(qy).min(0.0);
    let dist = outside + inside - r;
    (0.5 - dist).clamp(0.0, 1.0)
}

/// Source-over blend of a straight-alpha source colour with coverage `a`.
fn blend_rgb(dst: &mut Rgba<u8>, src: Rgb, a: f32) {
    let sa = a.clamp(0.0, 1.0);
    if sa <= 0.0 {
        return;
    }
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

    fn base(w: u32, h: u32, color: Rgb) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([color[0], color[1], color[2], 255]))
    }

    #[test]
    fn plain_decor_leaves_image_untouched() {
        let src = base(7, 5, [10, 20, 30]);
        let out = Decor::default().apply(src.clone());
        assert_eq!(out.dimensions(), (7, 5));
        assert_eq!(out, src);
        assert_eq!(Decor::default().final_size(7, 5), (7, 5));
    }

    #[test]
    fn choosing_a_background_adds_default_padding_only_when_unset() {
        let mut solid = Decor::default();
        assert_eq!(solid.pad, 0);
        solid.apply_default_background_padding();
        assert_eq!(solid.pad, DEFAULT_PAD);
        solid.pad = 24;
        solid.apply_default_background_padding();
        assert_eq!(solid.pad, 24);

        let mut gradient = Decor {
            bg_mode: BgMode::Gradient,
            ..Decor::default()
        };
        gradient.apply_default_background_padding();
        assert_eq!(gradient.pad, DEFAULT_PAD);

        let mut transparent = Decor {
            bg_mode: BgMode::Transparent,
            ..Decor::default()
        };
        transparent.apply_default_background_padding();
        assert_eq!(transparent.pad, 0);
    }

    #[test]
    fn solid_padding_adds_border_around_untouched_pixels() {
        let src = base(6, 4, [10, 120, 220]);
        let decor = Decor {
            bg_mode: BgMode::Solid,
            solid: [200, 100, 50],
            pad: 4,
            ..Decor::default()
        };
        let (fw, fh) = decor.final_size(6, 4);
        assert_eq!((fw, fh), (14, 12));
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (14, 12));
        assert_eq!(*out.get_pixel(0, 0), Rgba([200, 100, 50, 255]));
        assert_eq!(*out.get_pixel(3, 5), Rgba([200, 100, 50, 255]));
        assert_eq!(*out.get_pixel(4, 4), Rgba([10, 120, 220, 255]));
        assert_eq!(*out.get_pixel(9, 7), Rgba([10, 120, 220, 255]));
        assert_eq!(*out.get_pixel(10, 4), Rgba([200, 100, 50, 255]));
        assert_eq!(*out.get_pixel(13, 11), Rgba([200, 100, 50, 255]));
    }

    #[test]
    fn gradient_runs_diagonally_behind_screenshot() {
        let src = base(4, 4, [250, 250, 250]);
        let decor = Decor {
            bg_mode: BgMode::Gradient,
            grad_from: [255, 0, 0],
            grad_to: [0, 0, 255],
            pad: 3,
            ..Decor::default()
        };
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (10, 10));
        let tl = *out.get_pixel(0, 0);
        let br = *out.get_pixel(9, 9);
        assert!(
            tl[0] > 235 && tl[2] < 20,
            "top-left should be near start: {tl:?}"
        );
        assert!(
            br[2] > 235 && br[0] < 20,
            "bottom-right should be near end: {br:?}"
        );
        assert_eq!(*out.get_pixel(3, 3), Rgba([250, 250, 250, 255]));
        assert_eq!(*out.get_pixel(6, 6), Rgba([250, 250, 250, 255]));
    }

    #[test]
    fn transparent_background_keeps_alpha() {
        let src = base(4, 4, [12, 34, 56]);
        let decor = Decor {
            bg_mode: BgMode::Transparent,
            pad: 4,
            ..Decor::default()
        };
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (12, 12));
        assert_eq!(*out.get_pixel(0, 0), Rgba([0, 0, 0, 0]));
        assert_eq!(out.get_pixel(11, 11)[3], 0);
        assert_eq!(*out.get_pixel(4, 4), Rgba([12, 34, 56, 255]));
        assert_eq!(out.get_pixel(7, 7)[3], 255);
    }

    #[test]
    fn border_sits_between_background_and_screenshot() {
        let src = base(6, 4, [240, 240, 240]);
        let decor = Decor {
            bg_mode: BgMode::Solid,
            solid: [10, 20, 30],
            pad: 2,
            border_w: 3,
            border_color: [255, 0, 0],
            ..Decor::default()
        };
        let (fw, fh) = decor.final_size(6, 4);
        assert_eq!((fw, fh), (16, 14));
        let out = decor.apply(src);
        assert_eq!(*out.get_pixel(1, 5), Rgba([10, 20, 30, 255]));
        assert_eq!(*out.get_pixel(2, 5), Rgba([255, 0, 0, 255]));
        assert_eq!(*out.get_pixel(4, 5), Rgba([255, 0, 0, 255]));
        assert_eq!(*out.get_pixel(5, 5), Rgba([240, 240, 240, 255]));
        assert_eq!(*out.get_pixel(5, 8), Rgba([240, 240, 240, 255]));
        assert_eq!(*out.get_pixel(5, 9), Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn rounded_corners_clip_screenshot_and_show_background() {
        let src = base(12, 12, [255, 255, 255]);
        let decor = Decor {
            bg_mode: BgMode::Solid,
            solid: [0, 0, 0],
            pad: 4,
            radius: 5,
            ..Decor::default()
        };
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (20, 20));
        // The square's extreme corners are rounded away, revealing background.
        assert_eq!(*out.get_pixel(4, 4), Rgba([0, 0, 0, 255]));
        assert_eq!(*out.get_pixel(15, 15), Rgba([0, 0, 0, 255]));
        // Straight edges and the centre stay screenshot pixels.
        assert_eq!(*out.get_pixel(9, 4), Rgba([255, 255, 255, 255]));
        assert_eq!(*out.get_pixel(10, 10), Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn border_follows_rounded_outer_corner() {
        let src = base(16, 16, [200, 50, 50]);
        let decor = Decor {
            bg_mode: BgMode::Solid,
            solid: [5, 5, 5],
            pad: 2,
            border_w: 2,
            border_color: [255, 255, 255],
            radius: 6,
            ..Decor::default()
        };
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (24, 24));
        // Extreme outer corner is background, not border.
        assert_eq!(*out.get_pixel(2, 2), Rgba([5, 5, 5, 255]));
        // Top-centre border is fully border colour.
        assert_eq!(*out.get_pixel(12, 2), Rgba([255, 255, 255, 255]));
        // Centre stays the screenshot.
        assert_eq!(*out.get_pixel(12, 12), Rgba([200, 50, 50, 255]));
    }

    #[test]
    fn oversized_radius_and_padding_do_not_panic() {
        let src = base(4, 4, [1, 2, 3]);
        let decor = Decor {
            bg_mode: BgMode::Transparent,
            pad: MAX_PAD,
            radius: MAX_RADIUS,
            border_w: MAX_BORDER,
            ..Decor::default()
        };
        let out = decor.apply(src);
        let (w, h) = decor.final_size(4, 4);
        assert_eq!(
            (w, h),
            (
                4 + 2 * (MAX_PAD + MAX_BORDER),
                4 + 2 * (MAX_PAD + MAX_BORDER)
            )
        );
        assert_eq!(out.dimensions(), (w, h));
    }

    #[test]
    fn zero_border_width_draws_no_border_and_reserves_no_space() {
        let src = base(6, 4, [240, 240, 240]);
        let decor = Decor {
            bg_mode: BgMode::Solid,
            solid: [10, 20, 30],
            pad: 2,
            border_w: 0,
            border_color: [255, 0, 0],
            ..Decor::default()
        };
        let (fw, fh) = decor.final_size(6, 4);
        assert_eq!((fw, fh), (10, 8));
        let out = decor.apply(src);
        // No border ring: the background ends where the screenshot begins.
        assert_eq!(*out.get_pixel(0, 0), Rgba([10, 20, 30, 255]));
        assert_eq!(*out.get_pixel(2, 5), Rgba([240, 240, 240, 255]));
        assert_eq!(*out.get_pixel(5, 5), Rgba([240, 240, 240, 255]));
        assert!(!out.pixels().any(|p| *p == Rgba([255, 0, 0, 255])));
    }

    #[test]
    fn zero_border_width_keeps_alpha_on_transparent_background() {
        let src = base(6, 4, [240, 240, 240]);
        let decor = Decor {
            bg_mode: BgMode::Transparent,
            pad: 2,
            border_w: 0,
            ..Decor::default()
        };
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (10, 8));
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        assert_eq!(*out.get_pixel(2, 5), Rgba([240, 240, 240, 255]));
    }

    #[test]
    fn shadow_is_off_by_default_and_reserves_no_space() {
        let decor = Decor::default();
        assert!(!decor.shadow_enabled);
        assert_eq!(decor.shadow_margin(), 0);
        assert_eq!(decor.final_size(100, 50), (100, 50));
        let src = base(8, 8, [120, 130, 140]);
        let out = decor.apply(src.clone());
        assert_eq!(out, src);
    }

    #[test]
    fn shadow_expands_canvas_and_offset_follows_angle() {
        let src = base(8, 8, [200, 200, 200]);
        let decor = Decor {
            bg_mode: BgMode::Solid,
            solid: [240, 240, 240],
            shadow_enabled: true,
            shadow_color: [0, 0, 0],
            shadow_size: 0,
            shadow_depth: 6,
            shadow_angle: 0,
            shadow_opacity: 100,
            ..Decor::default()
        };
        assert_eq!(decor.shadow_margin(), 7);
        let (fw, fh) = decor.final_size(8, 8);
        assert_eq!((fw, fh), (22, 22));
        let out = decor.apply(src.clone());
        // Hard shadow shifted right: visible immediately right of the card.
        assert_eq!(*out.get_pixel(15, 11), Rgba([0, 0, 0, 255]));
        // Nothing cast on the left side.
        assert_eq!(*out.get_pixel(5, 11), Rgba([240, 240, 240, 255]));
        // Screenshot card stays untouched.
        assert_eq!(*out.get_pixel(11, 11), Rgba([200, 200, 200, 255]));

        let down = Decor {
            shadow_angle: 90,
            ..decor
        };
        let out = down.apply(src);
        assert_eq!(*out.get_pixel(11, 15), Rgba([0, 0, 0, 255]));
        assert_eq!(*out.get_pixel(15, 11), Rgba([240, 240, 240, 255]));
    }

    #[test]
    fn shadow_blur_and_opacity_soften_falloff() {
        let src = base(8, 8, [200, 200, 200]);
        let decor = Decor {
            bg_mode: BgMode::Solid,
            solid: [255, 255, 255],
            shadow_enabled: true,
            shadow_color: [0, 0, 0],
            shadow_size: 4,
            shadow_depth: 0,
            shadow_angle: 0,
            shadow_opacity: 50,
            ..Decor::default()
        };
        assert_eq!(decor.shadow_margin(), 5);
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (18, 18));
        // Just outside the edge the shadow is a partial, soft blend.
        let near = out.get_pixel(13, 9);
        assert!(
            near[0] < 255 && near[0] > 120,
            "near shadow edge should be partial: {near:?}"
        );
        // Further out the blur fades completely to the background.
        let far = out.get_pixel(17, 9);
        assert_eq!(*far, Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn shadow_on_transparent_background_keeps_alpha() {
        let src = base(8, 8, [200, 200, 200]);
        let decor = Decor {
            bg_mode: BgMode::Transparent,
            shadow_enabled: true,
            shadow_color: [0, 0, 0],
            shadow_size: 0,
            shadow_depth: 6,
            shadow_angle: 180,
            shadow_opacity: 100,
            ..Decor::default()
        };
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (22, 22));
        // Shadow cast left of the card is translucent-to-opaque black.
        let shadow_px = out.get_pixel(5, 11);
        assert!(
            shadow_px[3] > 240 && shadow_px[0] < 10,
            "expected dark shadow: {shadow_px:?}"
        );
        // Outside the shadow the canvas stays fully transparent.
        assert_eq!(out.get_pixel(20, 20)[3], 0);
        assert_eq!(*out.get_pixel(11, 11), Rgba([200, 200, 200, 255]));
    }

    #[test]
    fn browser_mockup_is_off_by_default() {
        let decor = Decor::default();
        assert!(!decor.browser_enabled);
        assert_eq!(decor.browser_chrome_height(1280), 0);
        assert_eq!(decor.final_size(1280, 720), (1280, 720));
        assert!(decor.is_plain());
    }

    #[test]
    fn browser_mockup_adds_chrome_and_keeps_screenshot_pixels() {
        let src = base(200, 100, [200, 50, 60]);
        let decor = Decor {
            bg_mode: BgMode::Solid,
            solid: [11, 18, 32],
            pad: 4,
            browser_enabled: true,
            browser_kind: BrowserKind::Chrome,
            browser_platform: BrowserPlatform::Linux,
            browser_color: BrowserKind::Chrome.default_color(),
            ..Decor::default()
        };
        let chrome_h = decor.browser_chrome_height(200);
        assert_eq!(chrome_h, browser::chrome_height(BrowserKind::Chrome, 200));
        assert!(chrome_h > 20);
        assert!(!decor.is_plain());
        assert_eq!(decor.final_size(200, 100), (208, 100 + chrome_h + 8));
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (208, 100 + chrome_h + 8));
        // Chrome fills the top band above the screenshot.
        assert_ne!(*out.get_pixel(4, 4), Rgba([11, 18, 32, 255]));
        // Screenshot pixels below the chrome are copied verbatim.
        assert_eq!(*out.get_pixel(4, 4 + chrome_h), Rgba([200, 50, 60, 255]));
        assert_eq!(
            *out.get_pixel(4 + 199, 4 + chrome_h + 99),
            Rgba([200, 50, 60, 255])
        );
    }

    #[test]
    fn browser_color_changes_the_chrome_tint() {
        let src = base(400, 120, [200, 200, 200]);
        let base_decor = Decor {
            browser_enabled: true,
            browser_kind: BrowserKind::Chrome,
            browser_platform: BrowserPlatform::Linux,
            ..Decor::default()
        };
        let chrome_h = base_decor.browser_chrome_height(400);
        let blue_decor = Decor {
            browser_color: [60, 120, 240],
            ..base_decor.clone()
        };
        let red_decor = Decor {
            browser_color: [240, 60, 40],
            ..base_decor
        };
        let blue = blue_decor.apply(src.clone());
        let red = red_decor.apply(src);
        assert_eq!(blue.dimensions(), red.dimensions());
        let bp = blue.get_pixel(5, chrome_h - 10);
        let rp = red.get_pixel(5, chrome_h - 10);
        assert!(bp[2] > bp[0], "blue mockup should be blue-tinted: {bp:?}");
        assert!(rp[0] > rp[2], "red mockup should be red-tinted: {rp:?}");
    }

    #[test]
    fn browser_platform_controls_differ() {
        let src = base(400, 120, [200, 200, 200]);
        let base_decor = Decor {
            browser_enabled: true,
            browser_kind: BrowserKind::Chrome,
            browser_color: BrowserKind::Chrome.default_color(),
            ..Decor::default()
        };
        let mac = Decor {
            browser_platform: BrowserPlatform::MacOs,
            ..base_decor.clone()
        }
        .apply(src.clone());
        let win = Decor {
            browser_platform: BrowserPlatform::Windows,
            ..base_decor.clone()
        }
        .apply(src.clone());
        let linux = Decor {
            browser_platform: BrowserPlatform::Linux,
            ..base_decor
        }
        .apply(src);
        assert_eq!(mac.dimensions(), win.dimensions());
        // macOS traffic-light red sits top-left.
        let mac_light = mac.get_pixel(14, 12);
        assert!(
            mac_light[0] > 180 && mac_light[1] < 150,
            "expected red traffic light: {mac_light:?}"
        );
        // Windows leaves the tab strip at the top-left; captions sit on the right.
        let win_px = win.get_pixel(12, 4);
        assert!(
            !(win_px[0] > 180 && win_px[1] < 150),
            "Windows top-left should not be a traffic light: {win_px:?}"
        );
        // Linux uses the same caption glyphs as Windows, on the right of the tab strip.
        let linux_close = linux.get_pixel(388, 12);
        let win_close = win.get_pixel(388, 12);
        assert_eq!(
            linux_close, win_close,
            "Linux and Windows captions should match"
        );
        assert_ne!(linux_close, linux.get_pixel(200, 8));
        // macOS uses the left area for controls, so its tab strip differs.
        assert_ne!(mac.get_pixel(20, 12), win.get_pixel(20, 12));
    }

    #[test]
    fn safari_uses_compact_single_row_chrome() {
        let base_decor = Decor {
            browser_enabled: true,
            browser_kind: BrowserKind::Chrome,
            ..Decor::default()
        };
        let safari = Decor {
            browser_kind: BrowserKind::Safari,
            browser_color: BrowserKind::Safari.default_color(),
            ..base_decor.clone()
        };
        assert_eq!(base_decor.browser_chrome_height(1280), 84);
        assert_eq!(safari.browser_chrome_height(1280), 52);
        assert_eq!(base_decor.final_size(1280, 720), (1280, 804));
        assert_eq!(safari.final_size(1280, 720), (1280, 772));
    }

    #[test]
    fn file_manager_mockup_adds_sidebar_and_keeps_screenshot_pixels() {
        let src = base(400, 160, [200, 50, 60]);
        let decor = Decor {
            fm_enabled: true,
            fm_kind: FileManagerKind::Dolphin,
            fm_color: FileManagerKind::Dolphin.default_color(),
            ..Decor::default()
        };
        let fm = decor.fm_frame(400);
        assert!(fm.sidebar > 40);
        assert_eq!(decor.fm_chrome_height(400), fm.top);
        assert!(fm.top > 20);
        assert!(fm.bottom > 8);
        let (fw, fh) = decor.final_size(400, 160);
        assert_eq!(fw, 400 + fm.sidebar);
        assert_eq!(fh, 160 + fm.top + fm.bottom);
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (fw, fh));
        assert_eq!(*out.get_pixel(fm.sidebar, fm.top), Rgba([200, 50, 60, 255]));
        assert_eq!(
            *out.get_pixel(fm.sidebar + 399, fm.top + 159),
            Rgba([200, 50, 60, 255])
        );
        // Sidebar is painted to the left of the screenshot.
        assert_ne!(*out.get_pixel(8, fm.top + 20), Rgba([200, 50, 60, 255]));
    }

    #[test]
    fn browser_mockup_combines_with_border_radius_and_shadow() {
        let src = base(100, 80, [20, 40, 60]);
        let decor = Decor {
            bg_mode: BgMode::Solid,
            solid: [12, 16, 24],
            pad: 2,
            radius: 10,
            border_w: 3,
            border_color: [250, 250, 250],
            shadow_enabled: true,
            shadow_color: [0, 0, 0],
            shadow_size: 5,
            shadow_depth: 4,
            shadow_angle: 90,
            shadow_opacity: 60,
            browser_enabled: true,
            browser_kind: BrowserKind::Firefox,
            browser_platform: BrowserPlatform::MacOs,
            browser_color: [226, 91, 30],
            ..Decor::default()
        };
        let chrome_h = decor.browser_chrome_height(100);
        let (fw, fh) = decor.final_size(100, 80);
        let off = decor.frame();
        assert!(off > 2 + 3);
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (fw, fh));
        // Background remains outside the shadow/card frame.
        assert_eq!(*out.get_pixel(0, 0), Rgba([12, 16, 24, 255]));
        // Top-centre border wraps the browser card.
        let border = out.get_pixel(off + 50, off - 1);
        assert_eq!(*border, Rgba([250, 250, 250, 255]));
        // Screenshot content starts below chrome, inside the card.
        let inner = out.get_pixel(off + 50, off + chrome_h + 40);
        assert_eq!(*inner, Rgba([20, 40, 60, 255]));
    }

    #[test]
    fn browser_and_file_manager_mockups_cannot_stack() {
        let src = base(400, 160, [200, 50, 60]);
        let decor = Decor {
            browser_enabled: true,
            browser_kind: BrowserKind::Chrome,
            fm_enabled: true,
            fm_kind: FileManagerKind::Dolphin,
            fm_color: FileManagerKind::Dolphin.default_color(),
            ..Decor::default()
        };
        assert!(!decor.browser_on());
        assert!(!decor.fm_on());
        assert_eq!(decor.browser_chrome_height(400), 0);
        assert_eq!(decor.fm_frame(400).top, 0);
        assert_eq!(decor.final_size(400, 160), (400, 160));
        assert!(decor.is_plain());
        let out = decor.apply(src);
        assert_eq!(out.dimensions(), (400, 160));
        assert_eq!(*out.get_pixel(0, 0), Rgba([200, 50, 60, 255]));
        assert_eq!(*out.get_pixel(399, 159), Rgba([200, 50, 60, 255]));
    }

    #[test]
    fn minimal_file_manager_drops_sidebar_for_every_kind() {
        let src = base(400, 160, [200, 50, 60]);
        for kind in FileManagerKind::ALL {
            let full = Decor {
                fm_enabled: true,
                fm_kind: kind,
                fm_color: kind.default_color(),
                ..Decor::default()
            };
            let minimal = Decor {
                fm_minimal: true,
                ..full.clone()
            };
            let full_frame = full.fm_frame(400);
            let min_frame = minimal.fm_frame(400);
            assert!(full_frame.sidebar > 40, "{} full sidebar", kind.name());
            assert_eq!(min_frame.sidebar, 0, "{} minimal sidebar", kind.name());
            assert_eq!(min_frame.bottom, 0, "{} minimal status bar", kind.name());
            assert_eq!(
                min_frame.top,
                full_frame.top,
                "{} keeps its toolbar",
                kind.name()
            );
            let (fw, fh) = minimal.final_size(400, 160);
            assert_eq!(fw, 400, "{} minimal width", kind.name());
            assert_eq!(fh, 160 + min_frame.top, "{} minimal height", kind.name());
            let out = minimal.apply(src.clone());
            assert_eq!(out.dimensions(), (fw, fh));
            assert_eq!(*out.get_pixel(0, min_frame.top), Rgba([200, 50, 60, 255]));
            assert_eq!(
                *out.get_pixel(399, min_frame.top + 159),
                Rgba([200, 50, 60, 255])
            );
            // Toolbar is painted above the untouched screenshot.
            assert_ne!(*out.get_pixel(8, 4), Rgba([200, 50, 60, 255]));
        }
    }

    #[test]
    fn browser_header_is_optional_and_editable() {
        let src = base(640, 200, [200, 50, 60]);
        let shown = Decor {
            browser_enabled: true,
            browser_kind: BrowserKind::Chrome,
            browser_header_enabled: true,
            browser_header: "example.com".to_string(),
            ..Decor::default()
        };
        let edited = Decor {
            browser_header: "docs.rust-lang.org".to_string(),
            ..shown.clone()
        };
        let hidden = Decor {
            browser_header_enabled: false,
            ..shown.clone()
        };
        let a = shown.apply(src.clone());
        let b = edited.apply(src.clone());
        let c = hidden.apply(src);
        assert_eq!(a.dimensions(), b.dimensions());
        assert_eq!(a.dimensions(), c.dimensions());
        assert_ne!(
            a.as_raw(),
            b.as_raw(),
            "edited browser header should change the chrome"
        );
        assert_ne!(
            a.as_raw(),
            c.as_raw(),
            "hidden browser header should change the chrome"
        );
        // Screenshot pixels stay put under the chrome.
        let chrome_h = shown.browser_chrome_height(640);
        assert_eq!(*c.get_pixel(10, chrome_h + 4), Rgba([200, 50, 60, 255]));
    }

    #[test]
    fn file_manager_header_is_optional_and_editable() {
        let src = base(640, 200, [200, 50, 60]);
        let shown = Decor {
            fm_enabled: true,
            fm_kind: FileManagerKind::Explorer,
            fm_header_enabled: true,
            fm_header: "Documents".to_string(),
            ..Decor::default()
        };
        let edited = Decor {
            fm_header: "Invoices".to_string(),
            ..shown.clone()
        };
        let hidden = Decor {
            fm_header_enabled: false,
            ..shown.clone()
        };
        let a = shown.apply(src.clone());
        let b = edited.apply(src.clone());
        let c = hidden.apply(src);
        assert_eq!(a.dimensions(), b.dimensions());
        assert_eq!(a.dimensions(), c.dimensions());
        assert_ne!(
            a.as_raw(),
            b.as_raw(),
            "edited file-manager header should change the chrome"
        );
        assert_ne!(
            a.as_raw(),
            c.as_raw(),
            "hidden file-manager header should change the chrome"
        );
        let fm = shown.fm_frame(640);
        assert_eq!(
            *c.get_pixel(fm.sidebar + 4, fm.top + 4),
            Rgba([200, 50, 60, 255])
        );
    }
}
