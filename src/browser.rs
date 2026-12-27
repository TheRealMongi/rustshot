//! Browser window mockup chrome: brand presets, window-control platforms and
//! a software renderer that wraps a screenshot in a browser frame.
//!
//! Default colours are each browser's neutral window chrome, not the logo
//! colour. Text uses the platform UI font. The screenshot itself is never
//! resampled. Chrome height scales with output width.

use image::RgbaImage;

use crate::chrome::{
    self, caption_close, caption_max, caption_min, chevron, close_x, dots_h, dots_v, draw_text,
    draw_text_clipped, fill_circle, fill_rect, fill_round_rect, fill_tab, hamburger, home, lock,
    plus, profile, reload, scale, search, shield, star, text_width, traffic_lights, UiFont, Weight,
};
use crate::decor::{lerp_rgb, ColorPreset, Rgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserKind {
    Chrome,
    Firefox,
    Edge,
    Safari,
    Opera,
    Brave,
    Vivaldi,
}

impl BrowserKind {
    pub const ALL: [BrowserKind; 7] = [
        BrowserKind::Chrome,
        BrowserKind::Firefox,
        BrowserKind::Edge,
        BrowserKind::Safari,
        BrowserKind::Opera,
        BrowserKind::Brave,
        BrowserKind::Vivaldi,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BrowserKind::Chrome => "Chrome",
            BrowserKind::Firefox => "Firefox",
            BrowserKind::Edge => "Edge",
            BrowserKind::Safari => "Safari",
            BrowserKind::Opera => "Opera",
            BrowserKind::Brave => "Brave",
            BrowserKind::Vivaldi => "Vivaldi",
        }
    }

    /// Neutral window-chrome colour used when that browser is chosen.
    pub fn default_color(self) -> Rgb {
        match self {
            BrowserKind::Chrome => [222, 225, 230],
            BrowserKind::Firefox => [240, 240, 244],
            BrowserKind::Edge => [243, 243, 243],
            BrowserKind::Safari => [236, 236, 236],
            BrowserKind::Opera => [242, 242, 242],
            BrowserKind::Brave => [232, 234, 237],
            BrowserKind::Vivaldi => [247, 247, 247],
        }
    }

    fn is_safari(self) -> bool {
        matches!(self, BrowserKind::Safari)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserPlatform {
    Windows,
    MacOs,
    Linux,
}

impl BrowserPlatform {
    pub const ALL: [BrowserPlatform; 3] = [
        BrowserPlatform::Windows,
        BrowserPlatform::MacOs,
        BrowserPlatform::Linux,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BrowserPlatform::Windows => "Windows",
            BrowserPlatform::MacOs => "macOS",
            BrowserPlatform::Linux => "Linux",
        }
    }

    fn font(self) -> UiFont {
        match self {
            BrowserPlatform::Windows => UiFont::Windows,
            BrowserPlatform::MacOs | BrowserPlatform::Linux => UiFont::Sans,
        }
    }
}

/// Neutral chrome colours for each browser, plus optional accent and graphite.
pub const BROWSER_COLOR_PRESETS: [ColorPreset; 9] = [
    ColorPreset {
        name: "Chrome",
        color: [222, 225, 230],
    },
    ColorPreset {
        name: "Firefox",
        color: [240, 240, 244],
    },
    ColorPreset {
        name: "Edge",
        color: [243, 243, 243],
    },
    ColorPreset {
        name: "Safari",
        color: [236, 236, 236],
    },
    ColorPreset {
        name: "Opera",
        color: [242, 242, 242],
    },
    ColorPreset {
        name: "Brave",
        color: [232, 234, 237],
    },
    ColorPreset {
        name: "Vivaldi",
        color: [247, 247, 247],
    },
    ColorPreset {
        name: "Graphite",
        color: [51, 65, 85],
    },
    ColorPreset {
        name: "Cloud",
        color: [226, 232, 240],
    },
];

/// Opera keeps a narrow sidebar beside the page. Other browsers add none.
pub fn sidebar_width(kind: BrowserKind, base_w: u32) -> u32 {
    if base_w == 0 || kind != BrowserKind::Opera {
        return 0;
    }
    (48.0 * scale(base_w)).round().max(28.0) as u32
}

/// Height of the browser chrome bar in output pixels for a base width.
pub fn chrome_height(kind: BrowserKind, base_w: u32) -> u32 {
    if base_w == 0 {
        return 0;
    }
    let s = scale(base_w);
    let logical = if kind.is_safari() { 52.0 } else { 84.0 };
    (logical * s).round().max(28.0) as u32
}

struct Theme {
    strip: Rgb,
    toolbar: Rgb,
    active_tab: Rgb,
    inactive_tab: Rgb,
    omnibox: Rgb,
    omnibox_border: Rgb,
    text: Rgb,
    muted: Rgb,
    line: Rgb,
    accent: Rgb,
    font: UiFont,
}

impl Theme {
    fn authentic(kind: BrowserKind, platform: BrowserPlatform) -> Self {
        let font = platform.font();
        match kind {
            BrowserKind::Chrome => Self {
                strip: [222, 225, 230],
                toolbar: [255, 255, 255],
                active_tab: [255, 255, 255],
                inactive_tab: [222, 225, 230],
                omnibox: [241, 243, 244],
                omnibox_border: [241, 243, 244],
                text: [32, 33, 36],
                muted: [95, 99, 104],
                line: [218, 220, 224],
                accent: [26, 115, 232],
                font,
            },
            BrowserKind::Firefox => Self {
                strip: [240, 240, 244],
                toolbar: [249, 249, 251],
                active_tab: [249, 249, 251],
                inactive_tab: [232, 232, 236],
                omnibox: [255, 255, 255],
                omnibox_border: [207, 207, 216],
                text: [21, 20, 26],
                muted: [91, 91, 102],
                line: [224, 224, 230],
                accent: [0, 97, 224],
                font,
            },
            BrowserKind::Edge => Self {
                strip: [232, 234, 237],
                toolbar: [255, 255, 255],
                active_tab: [255, 255, 255],
                inactive_tab: [232, 234, 237],
                omnibox: [243, 243, 243],
                omnibox_border: [225, 225, 225],
                text: [32, 32, 32],
                muted: [96, 96, 96],
                line: [218, 218, 218],
                accent: [0, 120, 212],
                font,
            },
            BrowserKind::Safari => Self {
                strip: [236, 236, 236],
                toolbar: [246, 246, 246],
                active_tab: [246, 246, 246],
                inactive_tab: [236, 236, 236],
                omnibox: [255, 255, 255],
                omnibox_border: [210, 210, 210],
                text: [29, 29, 31],
                muted: [110, 110, 115],
                line: [214, 214, 214],
                accent: [0, 122, 255],
                font,
            },
            BrowserKind::Opera => Self {
                strip: [236, 236, 236],
                toolbar: [250, 250, 250],
                active_tab: [250, 250, 250],
                inactive_tab: [228, 228, 228],
                omnibox: [255, 255, 255],
                omnibox_border: [214, 214, 214],
                text: [30, 30, 30],
                muted: [90, 90, 90],
                line: [214, 214, 214],
                accent: [255, 27, 45],
                font,
            },
            BrowserKind::Brave => Self {
                strip: [232, 234, 237],
                toolbar: [255, 255, 255],
                active_tab: [255, 255, 255],
                inactive_tab: [232, 234, 237],
                omnibox: [241, 243, 244],
                omnibox_border: [241, 243, 244],
                text: [32, 33, 36],
                muted: [95, 99, 104],
                line: [218, 220, 224],
                accent: [251, 84, 43],
                font,
            },
            BrowserKind::Vivaldi => Self {
                strip: [236, 236, 236],
                toolbar: [247, 247, 247],
                active_tab: [247, 247, 247],
                inactive_tab: [228, 228, 228],
                omnibox: [255, 255, 255],
                omnibox_border: [208, 208, 208],
                text: [40, 40, 40],
                muted: [96, 96, 96],
                line: [214, 214, 214],
                accent: [239, 57, 57],
                font,
            },
        }
    }

    fn tinted(kind: BrowserKind, platform: BrowserPlatform, color: Rgb) -> Self {
        let dark = chrome::luminance(color) < 0.52;
        let white = [255, 255, 255];
        let black = [0, 0, 0];
        let text = chrome::on_color(color);
        let muted = if dark {
            lerp_rgb(color, white, 0.62)
        } else {
            lerp_rgb(color, black, 0.48)
        };
        let strip = if dark {
            lerp_rgb(color, black, 0.18)
        } else {
            lerp_rgb(color, black, 0.06)
        };
        let toolbar = color;
        let active_tab = if dark {
            lerp_rgb(color, white, 0.10)
        } else {
            lerp_rgb(color, white, 0.55)
        };
        let omnibox = if dark {
            lerp_rgb(color, black, 0.28)
        } else {
            lerp_rgb(color, white, 0.72)
        };
        Self {
            strip,
            toolbar,
            active_tab,
            inactive_tab: strip,
            omnibox,
            omnibox_border: if dark {
                lerp_rgb(color, black, 0.4)
            } else {
                lerp_rgb(color, black, 0.16)
            },
            text,
            muted,
            line: if dark {
                lerp_rgb(color, black, 0.35)
            } else {
                lerp_rgb(color, black, 0.14)
            },
            accent: kind_accent(kind),
            font: platform.font(),
        }
    }
}

fn kind_accent(kind: BrowserKind) -> Rgb {
    match kind {
        BrowserKind::Chrome => [26, 115, 232],
        BrowserKind::Firefox => [0, 97, 224],
        BrowserKind::Edge => [0, 120, 212],
        BrowserKind::Safari => [0, 122, 255],
        BrowserKind::Opera => [255, 27, 45],
        BrowserKind::Brave => [251, 84, 43],
        BrowserKind::Vivaldi => [239, 57, 57],
    }
}

fn theme_for(kind: BrowserKind, platform: BrowserPlatform, color: Rgb) -> Theme {
    if color == kind.default_color() {
        Theme::authentic(kind, platform)
    } else {
        Theme::tinted(kind, platform, color)
    }
}

/// Paint the browser chrome into the top `chrome_h` rows of `img`.
pub fn paint_chrome(
    img: &mut RgbaImage,
    kind: BrowserKind,
    platform: BrowserPlatform,
    color: Rgb,
    chrome_h: u32,
    header: Option<&str>,
) {
    if chrome_h == 0 || img.width() == 0 {
        return;
    }
    let w = img.width() as f32;
    let h = chrome_h as f32;
    let s = scale(img.width());
    let theme = theme_for(kind, platform, color);

    if kind.is_safari() {
        fill_rect(img, 0.0, 0.0, w, h, theme.toolbar, 1.0);
        fill_rect(img, 0.0, h - s.max(1.0), w, s.max(1.0), theme.line, 1.0);
        paint_safari(img, w, h, s, platform, &theme, header);
        paint_controls(img, w, h * 0.5, s, platform, theme.text);
        return;
    }

    let tab_h = (40.0 / 84.0 * h).round();
    let tool_h = h - tab_h;
    fill_rect(img, 0.0, 0.0, w, tab_h, theme.strip, 1.0);
    fill_rect(img, 0.0, tab_h, w, tool_h, theme.toolbar, 1.0);
    fill_rect(img, 0.0, h - s.max(1.0), w, s.max(1.0), theme.line, 1.0);

    paint_tabs(img, w, tab_h, s, kind, platform, &theme, header);
    paint_toolbar(img, w, tab_h, tool_h, s, kind, &theme, header);
    paint_controls(img, w, tab_h * 0.5, s, platform, theme.text);
}

fn control_reserves(platform: BrowserPlatform, s: f32) -> (f32, f32) {
    match platform {
        BrowserPlatform::MacOs => (78.0 * s, 12.0 * s),
        BrowserPlatform::Windows | BrowserPlatform::Linux => (10.0 * s, 138.0 * s),
    }
}

fn paint_controls(
    img: &mut RgbaImage,
    w: f32,
    cy: f32,
    s: f32,
    platform: BrowserPlatform,
    color: Rgb,
) {
    match platform {
        BrowserPlatform::MacOs => traffic_lights(img, cy, s),
        BrowserPlatform::Windows | BrowserPlatform::Linux => {
            let btn = 46.0 * s;
            let start = w - 3.0 * btn;
            caption_min(img, start + 0.5 * btn, cy, s, color);
            caption_max(img, start + 1.5 * btn, cy, s, color);
            caption_close(img, start + 2.5 * btn, cy, s, color);
        }
    }
}

fn paint_tabs(
    img: &mut RgbaImage,
    w: f32,
    tab_h: f32,
    s: f32,
    kind: BrowserKind,
    platform: BrowserPlatform,
    theme: &Theme,
    header: Option<&str>,
) {
    let (left_res, right_res) = control_reserves(platform, s);
    let left = left_res + 4.0 * s;
    let right_edge = w - right_res;
    let font_px = (12.5 * s).clamp(8.0, 28.0);
    let tab_w = (196.0 * s)
        .min((right_edge - left - 36.0 * s) * 0.42)
        .max(72.0 * s);
    let gap = if matches!(kind, BrowserKind::Firefox | BrowserKind::Vivaldi) {
        4.0 * s
    } else {
        1.0 * s
    };

    for i in 0..2 {
        let tx = left + i as f32 * (tab_w + gap);
        if tx + 40.0 * s > right_edge {
            break;
        }
        let active = i == 0;
        let ty = if active { 6.0 * s } else { 8.0 * s };
        let th = tab_h - ty;
        if active {
            if matches!(kind, BrowserKind::Firefox) {
                fill_round_rect(
                    img,
                    tx,
                    ty,
                    tab_w,
                    th + 2.0 * s,
                    8.0 * s,
                    theme.active_tab,
                    1.0,
                );
            } else if matches!(kind, BrowserKind::Edge | BrowserKind::Vivaldi) {
                fill_round_rect(
                    img,
                    tx,
                    7.0 * s,
                    tab_w,
                    (tab_h - 12.0 * s).max(10.0 * s),
                    8.0 * s,
                    theme.active_tab,
                    1.0,
                );
            } else {
                fill_tab(img, tx, ty, tab_w, th + 1.0, 9.0 * s, theme.active_tab);
            }
        } else if matches!(
            kind,
            BrowserKind::Firefox | BrowserKind::Edge | BrowserKind::Vivaldi
        ) {
            fill_round_rect(
                img,
                tx,
                8.0 * s,
                tab_w,
                (tab_h - 14.0 * s).max(10.0 * s),
                8.0 * s,
                theme.inactive_tab,
                1.0,
            );
        }

        let cy = tab_h * 0.55;
        let fg = if active { theme.text } else { theme.muted };
        let fav = tx + 14.0 * s;
        fill_circle(img, fav, cy, 5.0 * s, theme.accent, 0.95);
        fill_circle(img, fav, cy, 2.2 * s, theme.active_tab, 0.9);

        let title = if active {
            header.unwrap_or("")
        } else {
            "New Tab"
        };
        let text_x = fav + 10.0 * s;
        let close_space = 22.0 * s;
        let max_title = (tx + tab_w - close_space - text_x).max(8.0);
        if !title.is_empty() {
            draw_text_clipped(
                img,
                text_x,
                cy,
                max_title,
                title,
                font_px,
                fg,
                1.0,
                theme.font,
                if active {
                    Weight::Medium
                } else {
                    Weight::Regular
                },
            );
        }
        if active {
            close_x(
                img,
                tx + tab_w - 14.0 * s,
                cy,
                3.6 * s,
                (1.2 * s).max(1.0),
                theme.muted,
                0.9,
            );
        }
    }

    let plus_cx = left + 2.0 * (tab_w + gap) + 14.0 * s;
    if plus_cx + 10.0 * s < right_edge {
        plus(
            img,
            plus_cx,
            tab_h * 0.55,
            5.0 * s,
            (1.4 * s).max(1.0),
            theme.muted,
        );
    }
}

fn paint_toolbar(
    img: &mut RgbaImage,
    w: f32,
    tab_h: f32,
    tool_h: f32,
    s: f32,
    kind: BrowserKind,
    theme: &Theme,
    header: Option<&str>,
) {
    let cy = tab_h + tool_h * 0.5;
    let line = (1.45 * s).max(1.0);
    let font_px = (13.0 * s).clamp(8.0, 28.0);
    let mut x = 14.0 * s;

    chevron(img, x + 8.0 * s, cy, 7.0 * s, true, line, theme.muted);
    x += 28.0 * s;
    chevron(
        img,
        x + 8.0 * s,
        cy,
        7.0 * s,
        false,
        line,
        lerp_rgb(theme.muted, theme.toolbar, 0.35),
    );
    x += 28.0 * s;
    reload(
        img,
        x + 8.0 * s,
        cy,
        6.4 * s,
        line,
        theme.muted,
        theme.toolbar,
    );
    x += 28.0 * s;

    if matches!(
        kind,
        BrowserKind::Chrome | BrowserKind::Brave | BrowserKind::Edge
    ) {
        home(img, x + 8.0 * s, cy, s, line, theme.muted);
        x += 28.0 * s;
    }

    let right_w = match kind {
        BrowserKind::Firefox => 118.0 * s,
        BrowserKind::Opera => 108.0 * s,
        _ => 112.0 * s,
    };
    let ax = x + 6.0 * s;
    let aw = (w - right_w - ax).max(80.0 * s);
    let ah = (30.0 * s).min(tool_h - 10.0 * s).max(16.0 * s);
    let ay = cy - ah * 0.5;
    let radius = if matches!(kind, BrowserKind::Firefox | BrowserKind::Safari) {
        8.0 * s
    } else {
        ah * 0.5
    };
    fill_round_rect(img, ax, ay, aw, ah, radius, theme.omnibox, 1.0);
    if theme.omnibox_border != theme.omnibox {
        chrome::stroke_round_rect(
            img,
            ax,
            ay,
            aw,
            ah,
            radius,
            s.max(1.0),
            theme.omnibox_border,
            1.0,
        );
    }

    let mut text_x = ax + 12.0 * s;
    if matches!(kind, BrowserKind::Firefox) {
        search(img, text_x + 5.0 * s, cy, 6.0 * s, line, theme.muted);
        text_x += 18.0 * s;
        if let Some(url) = header {
            draw_text_clipped(
                img,
                text_x,
                cy,
                (ax + aw - 12.0 * s - text_x).max(8.0),
                url,
                font_px,
                theme.text,
                1.0,
                theme.font,
                Weight::Regular,
            );
        }
    } else {
        if matches!(kind, BrowserKind::Brave) {
            shield(img, text_x + 5.0 * s, cy, s, theme.accent);
        } else {
            lock(img, text_x + 5.0 * s, cy, s, theme.muted);
        }
        text_x += 18.0 * s;
        let star_space = if matches!(
            kind,
            BrowserKind::Chrome | BrowserKind::Brave | BrowserKind::Edge
        ) {
            26.0 * s
        } else {
            10.0 * s
        };
        if let Some(url) = header {
            draw_text_clipped(
                img,
                text_x,
                cy,
                (ax + aw - star_space - text_x).max(8.0),
                url,
                font_px,
                theme.text,
                1.0,
                theme.font,
                Weight::Regular,
            );
        }
        if star_space > 16.0 * s && aw > 120.0 * s {
            star(
                img,
                ax + aw - 16.0 * s,
                cy,
                5.4 * s,
                (1.15 * s).max(1.0),
                theme.muted,
            );
        }
    }

    let menu_cx = w - 22.0 * s;
    match kind {
        BrowserKind::Firefox => {
            shield(img, menu_cx - 72.0 * s, cy, s, theme.muted);
            // Downloads arrow.
            let dx = menu_cx - 46.0 * s;
            chrome::fill_line(
                img,
                dx,
                cy - 5.0 * s,
                dx,
                cy + 3.0 * s,
                line,
                theme.muted,
                0.95,
            );
            chevron_down_small(img, dx, cy + 3.5 * s, 3.4 * s, line, theme.muted);
            chrome::fill_line(
                img,
                dx - 5.0 * s,
                cy + 6.0 * s,
                dx + 5.0 * s,
                cy + 6.0 * s,
                line,
                theme.muted,
                0.95,
            );
            hamburger(img, menu_cx, cy, 6.0 * s, line, theme.muted);
        }
        BrowserKind::Edge | BrowserKind::Opera | BrowserKind::Vivaldi => {
            profile(
                img,
                menu_cx - 36.0 * s,
                cy,
                9.0 * s,
                lerp_rgb(theme.toolbar, theme.muted, 0.25),
                theme.muted,
            );
            dots_h(img, menu_cx, cy, 5.0 * s, 1.6 * s, theme.muted);
        }
        _ => {
            profile(
                img,
                menu_cx - 36.0 * s,
                cy,
                9.0 * s,
                theme.accent,
                [255, 255, 255],
            );
            dots_v(img, menu_cx, cy, 5.0 * s, 1.6 * s, theme.muted);
        }
    }
}

fn chevron_down_small(
    img: &mut RgbaImage,
    cx: f32,
    cy: f32,
    size: f32,
    thickness: f32,
    color: Rgb,
) {
    chrome::chevron_down(img, cx, cy, size, thickness, color);
}

fn paint_safari(
    img: &mut RgbaImage,
    w: f32,
    h: f32,
    s: f32,
    platform: BrowserPlatform,
    theme: &Theme,
    header: Option<&str>,
) {
    let cy = h * 0.5;
    let (left_res, right_res) = control_reserves(platform, s);
    let line = (1.4 * s).max(1.0);
    let font_px = (13.0 * s).clamp(8.0, 28.0);

    let lx = left_res + 8.0 * s;
    // Sidebar button.
    fill_round_rect(
        img,
        lx,
        cy - 7.0 * s,
        16.0 * s,
        14.0 * s,
        3.0 * s,
        theme.muted,
        0.18,
    );
    chrome::stroke_round_rect(
        img,
        lx,
        cy - 7.0 * s,
        16.0 * s,
        14.0 * s,
        3.0 * s,
        line,
        theme.muted,
        0.9,
    );
    fill_rect(
        img,
        lx + 5.0 * s,
        cy - 5.0 * s,
        s.max(1.0),
        10.0 * s,
        theme.muted,
        0.9,
    );

    chevron(img, lx + 32.0 * s, cy, 6.5 * s, true, line, theme.muted);
    chevron(
        img,
        lx + 52.0 * s,
        cy,
        6.5 * s,
        false,
        line,
        lerp_rgb(theme.muted, theme.toolbar, 0.4),
    );

    let right_edge = w - right_res - 10.0 * s;
    let tabs_cx = right_edge - 8.0 * s;
    let plus_cx = right_edge - 32.0 * s;
    let share_cx = right_edge - 56.0 * s;

    let ax = lx + 72.0 * s;
    let aw = (share_cx - 22.0 * s - ax).max(90.0 * s);
    let ah = (28.0 * s).min(h - 16.0 * s).max(16.0 * s);
    let ay = cy - ah * 0.5;
    fill_round_rect(img, ax, ay, aw, ah, 7.0 * s, theme.omnibox, 1.0);
    chrome::stroke_round_rect(
        img,
        ax,
        ay,
        aw,
        ah,
        7.0 * s,
        s.max(1.0),
        theme.omnibox_border,
        1.0,
    );
    lock(img, ax + 16.0 * s, cy, s, theme.muted);
    if let Some(url) = header {
        let url_w = text_width(url, font_px, theme.font, Weight::Regular);
        let url_x = ax + (aw - url_w) * 0.5;
        if url_x > ax + 28.0 * s {
            draw_text(
                img,
                url_x,
                cy,
                url,
                font_px,
                theme.text,
                1.0,
                theme.font,
                Weight::Regular,
            );
        } else {
            draw_text_clipped(
                img,
                ax + 30.0 * s,
                cy,
                aw - 52.0 * s,
                url,
                font_px,
                theme.text,
                1.0,
                theme.font,
                Weight::Regular,
            );
        }
    }
    reload(
        img,
        ax + aw - 16.0 * s,
        cy,
        5.2 * s,
        line,
        theme.muted,
        theme.omnibox,
    );

    // Share.
    let tray = 5.0 * s;
    chrome::fill_line(
        img,
        share_cx - tray,
        cy - 1.0 * s,
        share_cx - tray,
        cy + tray,
        line,
        theme.muted,
        0.95,
    );
    chrome::fill_line(
        img,
        share_cx - tray,
        cy + tray,
        share_cx + tray,
        cy + tray,
        line,
        theme.muted,
        0.95,
    );
    chrome::fill_line(
        img,
        share_cx + tray,
        cy + tray,
        share_cx + tray,
        cy - 1.0 * s,
        line,
        theme.muted,
        0.95,
    );
    chrome::fill_line(
        img,
        share_cx,
        cy + 2.0 * s,
        share_cx,
        cy - 6.0 * s,
        line,
        theme.muted,
        0.95,
    );
    chrome::chevron_up(img, share_cx, cy - 6.0 * s, 3.6 * s, line, theme.muted);

    plus(img, plus_cx, cy, 5.0 * s, line, theme.muted);

    // Tab overview.
    fill_round_rect(
        img,
        tabs_cx - 7.0 * s,
        cy - 5.5 * s,
        12.0 * s,
        10.0 * s,
        2.0 * s,
        theme.toolbar,
        1.0,
    );
    chrome::stroke_round_rect(
        img,
        tabs_cx - 7.0 * s,
        cy - 5.5 * s,
        12.0 * s,
        10.0 * s,
        2.0 * s,
        line,
        theme.muted,
        0.95,
    );
    fill_round_rect(
        img,
        tabs_cx - 4.0 * s,
        cy - 3.0 * s,
        12.0 * s,
        10.0 * s,
        2.0 * s,
        theme.toolbar,
        1.0,
    );
    chrome::stroke_round_rect(
        img,
        tabs_cx - 4.0 * s,
        cy - 3.0 * s,
        12.0 * s,
        10.0 * s,
        2.0 * s,
        line,
        theme.muted,
        0.95,
    );
}

/// Paint Opera's sidebar into the card rows below the browser toolbar.
pub fn paint_sidebar(
    img: &mut RgbaImage,
    kind: BrowserKind,
    color: Rgb,
    y: u32,
    h: u32,
    side: u32,
) {
    if kind != BrowserKind::Opera || side == 0 || h == 0 {
        return;
    }
    let s = scale(img.width().saturating_sub(side).max(1));
    let theme = theme_for(kind, BrowserPlatform::Linux, color);
    let rail = if color == kind.default_color() {
        [43, 43, 43]
    } else {
        theme.strip
    };
    fill_rect(img, 0.0, y as f32, side as f32, h as f32, rail, 1.0);
    let cx = side as f32 * 0.5;
    let icon = if chrome::luminance(rail) < 0.5 {
        [230, 230, 230]
    } else {
        theme.muted
    };
    let mut iy = y as f32 + 22.0 * s;
    // Easy-setup, bookmarks, and history marks.
    fill_circle(img, cx, iy, 7.0 * s, theme.accent, 1.0);
    iy += 36.0 * s;
    for _ in 0..4 {
        chrome::stroke_round_rect(
            img,
            cx - 7.0 * s,
            iy - 6.0 * s,
            14.0 * s,
            12.0 * s,
            2.0 * s,
            (1.3 * s).max(1.0),
            icon,
            0.9,
        );
        iy += 32.0 * s;
    }
}
