//! File-manager window mockup chrome: brand presets and a software renderer
//! that wraps a screenshot in a file-manager frame.
//!
//! Supported file managers:
//!   - Windows Explorer  (Windows 11)
//!   - macOS Finder
//!   - Nautilus          (GNOME Files)
//!   - Dolphin           (KDE, Breeze dark)
//!   - Thunar            (Xfce)
//!   - Nemo              (Cinnamon)
//!
//! The screenshot is never resampled. A sidebar is added beside it and a
//! status bar below it when that file manager uses one. Minimal mode keeps
//! the title and toolbar and drops the sidebar and status bar. Chrome sizes
//! scale with the screenshot width.

use image::RgbaImage;

use crate::chrome::{
    self, caption_close, caption_max, caption_min, chevron, chevron_down, chevron_up, draw_text,
    draw_text_clipped, fill_rect, fill_round_rect, folder, hamburger, home, plus, scale, search,
    text_width, traffic_lights, UiFont, Weight,
};
use crate::decor::{lerp_rgb, ColorPreset, Rgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileManagerKind {
    Explorer,
    Finder,
    Nautilus,
    Dolphin,
    Thunar,
    Nemo,
}

impl FileManagerKind {
    pub const ALL: [FileManagerKind; 6] = [
        FileManagerKind::Explorer,
        FileManagerKind::Finder,
        FileManagerKind::Nautilus,
        FileManagerKind::Dolphin,
        FileManagerKind::Thunar,
        FileManagerKind::Nemo,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FileManagerKind::Explorer => "Explorer",
            FileManagerKind::Finder => "Finder",
            FileManagerKind::Nautilus => "Nautilus",
            FileManagerKind::Dolphin => "Dolphin",
            FileManagerKind::Thunar => "Thunar",
            FileManagerKind::Nemo => "Nemo",
        }
    }

    /// Neutral window-chrome colour for each file manager.
    pub fn default_color(self) -> Rgb {
        match self {
            FileManagerKind::Explorer => [243, 243, 243],
            FileManagerKind::Finder => [246, 246, 246],
            FileManagerKind::Nautilus => [250, 250, 250],
            FileManagerKind::Dolphin => [49, 54, 59],
            FileManagerKind::Thunar => [237, 236, 235],
            FileManagerKind::Nemo => [242, 242, 242],
        }
    }

    fn font(self) -> UiFont {
        match self {
            FileManagerKind::Explorer => UiFont::Windows,
            _ => UiFont::Sans,
        }
    }
}

pub const FM_COLOR_PRESETS: [ColorPreset; 8] = [
    ColorPreset {
        name: "Explorer",
        color: [243, 243, 243],
    },
    ColorPreset {
        name: "Finder",
        color: [246, 246, 246],
    },
    ColorPreset {
        name: "Nautilus",
        color: [250, 250, 250],
    },
    ColorPreset {
        name: "Dolphin",
        color: [49, 54, 59],
    },
    ColorPreset {
        name: "Thunar",
        color: [237, 236, 235],
    },
    ColorPreset {
        name: "Nemo",
        color: [242, 242, 242],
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

/// Extra pixels a file-manager frame adds around the screenshot.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub top: u32,
    pub bottom: u32,
    pub sidebar: u32,
}

pub fn frame(kind: FileManagerKind, content_w: u32, minimal: bool) -> Frame {
    if content_w == 0 {
        return Frame::default();
    }
    let s = scale(content_w);
    let (top, bottom, sidebar) = match kind {
        FileManagerKind::Explorer => (118.0, 0.0, 196.0),
        FileManagerKind::Finder => (52.0, 0.0, 188.0),
        FileManagerKind::Nautilus => (48.0, 0.0, 196.0),
        FileManagerKind::Dolphin => (74.0, 26.0, 176.0),
        FileManagerKind::Thunar => (64.0, 22.0, 156.0),
        FileManagerKind::Nemo => (66.0, 22.0, 168.0),
    };
    Frame {
        top: (top * s).round().max(24.0) as u32,
        bottom: if minimal || bottom <= 0.0 {
            0
        } else {
            (bottom * s).round().max(14.0) as u32
        },
        sidebar: if minimal {
            0
        } else {
            (sidebar * s).round().max(72.0) as u32
        },
    }
}

struct Theme {
    title: Rgb,
    toolbar: Rgb,
    sidebar: Rgb,
    sidebar_sel: Rgb,
    text: Rgb,
    muted: Rgb,
    icon: Rgb,
    line: Rgb,
    field: Rgb,
    field_border: Rgb,
    accent: Rgb,
    status: Rgb,
    font: UiFont,
    dark: bool,
}

impl Theme {
    fn authentic(kind: FileManagerKind) -> Self {
        match kind {
            FileManagerKind::Explorer => Self {
                title: [243, 243, 243],
                toolbar: [249, 249, 249],
                sidebar: [243, 243, 243],
                sidebar_sel: [224, 238, 249],
                text: [26, 26, 26],
                muted: [96, 96, 96],
                icon: [70, 70, 70],
                line: [229, 229, 229],
                field: [255, 255, 255],
                field_border: [210, 210, 210],
                accent: [0, 120, 212],
                status: [243, 243, 243],
                font: kind.font(),
                dark: false,
            },
            FileManagerKind::Finder => Self {
                title: [246, 246, 246],
                toolbar: [246, 246, 246],
                sidebar: [236, 236, 236],
                sidebar_sel: [0, 122, 255],
                text: [29, 29, 31],
                muted: [110, 110, 115],
                icon: [80, 80, 84],
                line: [214, 214, 214],
                field: [255, 255, 255],
                field_border: [206, 206, 206],
                accent: [0, 122, 255],
                status: [246, 246, 246],
                font: kind.font(),
                dark: false,
            },
            FileManagerKind::Nautilus => Self {
                title: [250, 250, 250],
                toolbar: [250, 250, 250],
                sidebar: [246, 245, 244],
                sidebar_sel: [220, 228, 240],
                text: [46, 52, 54],
                muted: [94, 92, 100],
                icon: [61, 56, 70],
                line: [222, 221, 218],
                field: [255, 255, 255],
                field_border: [205, 199, 194],
                accent: [53, 132, 228],
                status: [250, 250, 250],
                font: kind.font(),
                dark: false,
            },
            FileManagerKind::Dolphin => Self {
                title: [49, 54, 59],
                toolbar: [49, 54, 59],
                sidebar: [42, 46, 50],
                sidebar_sel: [61, 174, 233],
                text: [252, 252, 252],
                muted: [160, 160, 160],
                icon: [220, 220, 220],
                line: [29, 32, 35],
                field: [35, 38, 41],
                field_border: [78, 84, 90],
                accent: [61, 174, 233],
                status: [42, 46, 50],
                font: kind.font(),
                dark: true,
            },
            FileManagerKind::Thunar => Self {
                title: [237, 236, 235],
                toolbar: [237, 236, 235],
                sidebar: [232, 230, 227],
                sidebar_sel: [196, 214, 232],
                text: [40, 40, 40],
                muted: [100, 98, 94],
                icon: [70, 68, 64],
                line: [206, 203, 198],
                field: [255, 255, 255],
                field_border: [186, 182, 176],
                accent: [64, 132, 196],
                status: [232, 230, 227],
                font: kind.font(),
                dark: false,
            },
            FileManagerKind::Nemo => Self {
                title: [242, 242, 242],
                toolbar: [248, 248, 248],
                sidebar: [236, 236, 236],
                sidebar_sel: [210, 226, 240],
                text: [40, 40, 40],
                muted: [100, 100, 100],
                icon: [70, 70, 70],
                line: [214, 214, 214],
                field: [255, 255, 255],
                field_border: [196, 196, 196],
                accent: [78, 154, 6],
                status: [236, 236, 236],
                font: kind.font(),
                dark: false,
            },
        }
    }

    fn tinted(kind: FileManagerKind, color: Rgb) -> Self {
        let dark = chrome::luminance(color) < 0.48;
        let white = [255, 255, 255];
        let black = [0, 0, 0];
        let text = chrome::on_color(color);
        Self {
            title: if dark {
                lerp_rgb(color, black, 0.12)
            } else {
                lerp_rgb(color, black, 0.04)
            },
            toolbar: color,
            sidebar: if dark {
                lerp_rgb(color, black, 0.16)
            } else {
                lerp_rgb(color, black, 0.06)
            },
            sidebar_sel: if dark {
                lerp_rgb(color, white, 0.18)
            } else {
                lerp_rgb(color, [0, 120, 212], 0.28)
            },
            text,
            muted: if dark {
                lerp_rgb(color, white, 0.55)
            } else {
                lerp_rgb(color, black, 0.46)
            },
            icon: text,
            line: if dark {
                lerp_rgb(color, black, 0.32)
            } else {
                lerp_rgb(color, black, 0.14)
            },
            field: if dark {
                lerp_rgb(color, black, 0.22)
            } else {
                lerp_rgb(color, white, 0.7)
            },
            field_border: if dark {
                lerp_rgb(color, white, 0.18)
            } else {
                lerp_rgb(color, black, 0.18)
            },
            accent: [61, 174, 233],
            status: if dark {
                lerp_rgb(color, black, 0.1)
            } else {
                lerp_rgb(color, black, 0.05)
            },
            font: kind.font(),
            dark,
        }
    }
}

fn theme_for(kind: FileManagerKind, color: Rgb) -> Theme {
    if color == kind.default_color() {
        Theme::authentic(kind)
    } else {
        Theme::tinted(kind, color)
    }
}

/// Paint file-manager chrome onto a card that already has room for the
/// sidebar, top chrome and status bar. The screenshot hole is left untouched.
/// Minimal mode paints only the title and toolbar.
pub fn paint_chrome(
    img: &mut RgbaImage,
    kind: FileManagerKind,
    color: Rgb,
    content_w: u32,
    content_h: u32,
    minimal: bool,
    header: Option<&str>,
) {
    let layout = frame(kind, content_w, minimal);
    if layout.top == 0 || img.width() == 0 {
        return;
    }
    let s = scale(content_w);
    let theme = theme_for(kind, color);
    let w = img.width() as f32;
    let h = img.height() as f32;
    let top = layout.top as f32;
    let side = layout.sidebar as f32;
    let bottom = layout.bottom as f32;

    fill_rect(img, 0.0, 0.0, w, top, theme.toolbar, 1.0);
    if side > 0.0 {
        fill_rect(img, 0.0, top, side, content_h as f32, theme.sidebar, 1.0);
    }
    if bottom > 0.0 {
        fill_rect(img, 0.0, h - bottom, w, bottom, theme.status, 1.0);
    }

    match kind {
        FileManagerKind::Explorer => paint_explorer(img, w, top, side, s, &theme, header),
        FileManagerKind::Finder => {
            paint_finder(img, w, top, side, content_h as f32, s, &theme, header)
        }
        FileManagerKind::Nautilus => {
            paint_nautilus(img, w, top, side, content_h as f32, s, &theme, header)
        }
        FileManagerKind::Dolphin => paint_dolphin(
            img,
            w,
            h,
            top,
            side,
            bottom,
            content_h as f32,
            s,
            &theme,
            header,
        ),
        FileManagerKind::Thunar => paint_thunar(
            img,
            w,
            h,
            top,
            side,
            bottom,
            content_h as f32,
            s,
            &theme,
            header,
        ),
        FileManagerKind::Nemo => paint_nemo(
            img,
            w,
            h,
            top,
            side,
            bottom,
            content_h as f32,
            s,
            &theme,
            header,
        ),
    }
}

fn paint_explorer(
    img: &mut RgbaImage,
    w: f32,
    top: f32,
    side: f32,
    s: f32,
    theme: &Theme,
    header: Option<&str>,
) {
    let title_h = (32.0 / 118.0) * top;
    let cmd_h = (42.0 / 118.0) * top;
    let addr_y = title_h + cmd_h;
    let font = (12.5 * s).clamp(8.0, 26.0);
    let line = (1.35 * s).max(1.0);

    fill_rect(img, 0.0, 0.0, w, title_h, theme.title, 1.0);
    folder(img, 16.0 * s, title_h * 0.5, s, [255, 196, 64]);
    if let Some(title) = header {
        let title_max = (w - 28.0 * s - 150.0 * s).max(24.0 * s);
        draw_text_clipped(
            img,
            28.0 * s,
            title_h * 0.5,
            title_max,
            title,
            font,
            theme.text,
            1.0,
            theme.font,
            Weight::Regular,
        );
    }
    win_captions(img, w, title_h * 0.5, s, theme.text);

    // Command bar.
    fill_rect(img, 0.0, title_h, w, cmd_h, theme.toolbar, 1.0);
    let cmds = ["New", "Cut", "Copy", "Paste", "Rename", "Share", "Delete"];
    let mut x = 14.0 * s;
    let cy = title_h + cmd_h * 0.5;
    for (i, label) in cmds.iter().enumerate() {
        if i == 1 || i == 5 {
            fill_rect(img, x, cy - 8.0 * s, s.max(1.0), 16.0 * s, theme.line, 1.0);
            x += 10.0 * s;
        }
        let tw = text_width(label, font, theme.font, Weight::Regular);
        if x + tw + 16.0 * s > w - 120.0 * s {
            break;
        }
        draw_text(
            img,
            x,
            cy,
            label,
            font,
            theme.text,
            1.0,
            theme.font,
            Weight::Regular,
        );
        x += tw + 16.0 * s;
    }
    let sort = "Sort";
    let view = "View";
    let view_w = text_width(view, font, theme.font, Weight::Regular);
    let sort_w = text_width(sort, font, theme.font, Weight::Regular);
    draw_text(
        img,
        w - 18.0 * s - view_w,
        cy,
        view,
        font,
        theme.text,
        1.0,
        theme.font,
        Weight::Regular,
    );
    draw_text(
        img,
        w - 34.0 * s - view_w - sort_w,
        cy,
        sort,
        font,
        theme.text,
        1.0,
        theme.font,
        Weight::Regular,
    );

    // Address row.
    let ay = addr_y + (top - addr_y) * 0.5;
    chevron(img, 16.0 * s, ay, 6.0 * s, true, line, theme.icon);
    chevron(
        img,
        36.0 * s,
        ay,
        6.0 * s,
        false,
        line,
        lerp_rgb(theme.icon, theme.toolbar, 0.4),
    );
    chevron_up(img, 56.0 * s, ay, 5.5 * s, line, theme.icon);

    let search_w = (168.0 * s).min(w * 0.22);
    let field_h = (26.0 * s).min(top - addr_y - 8.0 * s).max(14.0);
    let bx = 72.0 * s;
    let bw = (w - search_w - 24.0 * s - bx).max(60.0 * s);
    field(img, bx, ay - field_h * 0.5, bw, field_h, 4.0 * s, theme);
    folder(img, bx + 14.0 * s, ay, s * 0.85, [255, 196, 64]);
    if let Some(location) = header {
        draw_text(
            img,
            bx + 26.0 * s,
            ay,
            "This PC",
            font,
            theme.muted,
            1.0,
            theme.font,
            Weight::Regular,
        );
        let pc_w = text_width("This PC", font, theme.font, Weight::Regular);
        chevron(
            img,
            bx + 32.0 * s + pc_w,
            ay,
            4.0 * s,
            false,
            line,
            theme.muted,
        );
        let loc_x = bx + 42.0 * s + pc_w;
        draw_text_clipped(
            img,
            loc_x,
            ay,
            (bx + bw - 8.0 * s - loc_x).max(8.0),
            location,
            font,
            theme.text,
            1.0,
            theme.font,
            Weight::Regular,
        );
    }

    let sx = w - 12.0 * s - search_w;
    field(
        img,
        sx,
        ay - field_h * 0.5,
        search_w,
        field_h,
        4.0 * s,
        theme,
    );
    search(img, sx + 14.0 * s, ay, 5.5 * s, line, theme.muted);
    let search_label = match header {
        Some(location) => format!("Search {location}"),
        None => "Search".to_string(),
    };
    draw_text_clipped(
        img,
        sx + 26.0 * s,
        ay,
        (search_w - 34.0 * s).max(8.0),
        &search_label,
        font,
        theme.muted,
        1.0,
        theme.font,
        Weight::Regular,
    );

    // Navigation pane.
    if side > 1.0 {
        let items = [
            ("Home", false),
            ("Gallery", false),
            ("Desktop", false),
            ("Downloads", false),
            ("Documents", true),
            ("Pictures", false),
            ("Music", false),
            ("This PC", false),
        ];
        paint_sidebar(img, side, top, s, theme, &items, false, header);
        fill_rect(
            img,
            side - s.max(1.0),
            top,
            s.max(1.0),
            img.height() as f32 - top,
            theme.line,
            1.0,
        );
    }
}

fn paint_finder(
    img: &mut RgbaImage,
    w: f32,
    top: f32,
    side: f32,
    content_h: f32,
    s: f32,
    theme: &Theme,
    header: Option<&str>,
) {
    let cy = top * 0.5;
    let font = (13.0 * s).clamp(8.0, 26.0);
    let line = (1.35 * s).max(1.0);
    traffic_lights(img, cy, s);

    if let Some(title) = header {
        let tw = text_width(title, font, theme.font, Weight::Semibold);
        let title_max = (w * 0.42).max(40.0 * s);
        if tw <= title_max {
            draw_text(
                img,
                (w - tw) * 0.5,
                cy,
                title,
                font,
                theme.text,
                1.0,
                theme.font,
                Weight::Semibold,
            );
        } else {
            draw_text_clipped(
                img,
                (w - title_max) * 0.5,
                cy,
                title_max,
                title,
                font,
                theme.text,
                1.0,
                theme.font,
                Weight::Semibold,
            );
        }
    }

    // With a sidebar, navigation starts over the content pane. Minimal mode
    // has no sidebar, so the controls sit just after the traffic lights.
    let nav_x = if side > 1.0 { side } else { 78.0 * s };
    chevron(img, nav_x + 18.0 * s, cy, 6.0 * s, true, line, theme.icon);
    chevron(
        img,
        nav_x + 38.0 * s,
        cy,
        6.0 * s,
        false,
        line,
        lerp_rgb(theme.icon, theme.toolbar, 0.35),
    );

    // View switcher: icons, list, columns, gallery.
    let vx = nav_x + 58.0 * s;
    let vw = 96.0 * s;
    let vh = 24.0 * s;
    fill_round_rect(
        img,
        vx,
        cy - vh * 0.5,
        vw,
        vh,
        6.0 * s,
        lerp_rgb(theme.toolbar, theme.muted, 0.14),
        1.0,
    );
    fill_round_rect(
        img,
        vx + 2.0 * s,
        cy - vh * 0.5 + 2.0 * s,
        22.0 * s,
        vh - 4.0 * s,
        5.0 * s,
        [255, 255, 255],
        1.0,
    );
    for dy in 0..2 {
        for dx in 0..2 {
            fill_rect(
                img,
                vx + 7.0 * s + dx as f32 * 6.0 * s,
                cy - 5.0 * s + dy as f32 * 6.0 * s,
                4.0 * s,
                4.0 * s,
                theme.icon,
                0.9,
            );
        }
    }
    for row in 0..3 {
        fill_rect(
            img,
            vx + 30.0 * s,
            cy - 5.0 * s + row as f32 * 4.2 * s,
            12.0 * s,
            s.max(1.0),
            theme.icon,
            0.8,
        );
    }
    for col in 0..3 {
        fill_rect(
            img,
            vx + 52.0 * s + col as f32 * 4.2 * s,
            cy - 6.0 * s,
            s.max(1.0),
            12.0 * s,
            theme.icon,
            0.8,
        );
    }
    fill_round_rect(
        img,
        vx + 74.0 * s,
        cy - 5.0 * s,
        12.0 * s,
        10.0 * s,
        1.5 * s,
        theme.icon,
        0.75,
    );

    let search_w = (150.0 * s).min(w * 0.2);
    let sx = w - 14.0 * s - search_w;
    let sh = 24.0 * s;
    field(img, sx, cy - sh * 0.5, search_w, sh, sh * 0.5, theme);
    search(img, sx + 14.0 * s, cy, 5.2 * s, line, theme.muted);
    draw_text(
        img,
        sx + 26.0 * s,
        cy,
        "Search",
        font,
        theme.muted,
        1.0,
        theme.font,
        Weight::Regular,
    );

    if side > 1.0 {
        let items = [
            ("Favorites", false),
            ("Documents", true),
            ("Downloads", false),
            ("Desktop", false),
            ("Applications", false),
        ];
        // Section label.
        draw_text(
            img,
            14.0 * s,
            top + 16.0 * s,
            "Favorites",
            (11.0 * s).clamp(7.0, 22.0),
            theme.muted,
            1.0,
            theme.font,
            Weight::Semibold,
        );
        paint_sidebar_at(
            img,
            side,
            top + 28.0 * s,
            content_h,
            s,
            theme,
            &items[1..],
            true,
            header,
        );
        fill_rect(
            img,
            side - s.max(1.0),
            top,
            s.max(1.0),
            content_h,
            theme.line,
            1.0,
        );
    }
}

fn paint_nautilus(
    img: &mut RgbaImage,
    w: f32,
    top: f32,
    side: f32,
    content_h: f32,
    s: f32,
    theme: &Theme,
    header: Option<&str>,
) {
    let cy = top * 0.5;
    let font = (13.0 * s).clamp(8.0, 26.0);
    let line = (1.4 * s).max(1.0);

    // Linked back / forward.
    let bx = 10.0 * s;
    let bh = 28.0 * s;
    fill_round_rect(
        img,
        bx,
        cy - bh * 0.5,
        56.0 * s,
        bh,
        8.0 * s,
        lerp_rgb(theme.toolbar, theme.muted, 0.08),
        1.0,
    );
    chevron(img, bx + 16.0 * s, cy, 6.0 * s, true, line, theme.icon);
    chevron(
        img,
        bx + 40.0 * s,
        cy,
        6.0 * s,
        false,
        line,
        lerp_rgb(theme.icon, theme.toolbar, 0.35),
    );

    // Path button.
    if let Some(path) = header {
        let pw = (text_width(path, font, theme.font, Weight::Medium) + 28.0 * s)
            .min((w * 0.42).max(72.0 * s));
        let px = (w - pw) * 0.5;
        fill_round_rect(
            img,
            px,
            cy - 14.0 * s,
            pw,
            28.0 * s,
            8.0 * s,
            theme.field,
            1.0,
        );
        chrome::stroke_round_rect(
            img,
            px,
            cy - 14.0 * s,
            pw,
            28.0 * s,
            8.0 * s,
            s.max(1.0),
            theme.field_border,
            1.0,
        );
        draw_text_clipped(
            img,
            px + 14.0 * s,
            cy,
            (pw - 22.0 * s).max(8.0),
            path,
            font,
            theme.text,
            1.0,
            theme.font,
            Weight::Medium,
        );
    }

    // Right tools and GNOME window buttons.
    let close_x = w - 22.0 * s;
    caption_close(img, close_x, cy, s, theme.icon);
    caption_max(img, close_x - 28.0 * s, cy, s, theme.icon);
    caption_min(img, close_x - 56.0 * s, cy, s, theme.icon);
    hamburger(img, close_x - 86.0 * s, cy, 6.0 * s, line, theme.icon);
    search(img, close_x - 112.0 * s, cy, 6.0 * s, line, theme.icon);

    if side > 1.0 {
        let items = [
            ("Recent", false),
            ("Starred", false),
            ("Home", true),
            ("Documents", false),
            ("Downloads", false),
            ("Music", false),
            ("Pictures", false),
            ("Trash", false),
        ];
        paint_sidebar(img, side, top, s, theme, &items, false, header);
        fill_rect(
            img,
            side - s.max(1.0),
            top,
            s.max(1.0),
            content_h,
            theme.line,
            1.0,
        );
    }
}

fn paint_dolphin(
    img: &mut RgbaImage,
    w: f32,
    h: f32,
    top: f32,
    side: f32,
    bottom: f32,
    content_h: f32,
    s: f32,
    theme: &Theme,
    header: Option<&str>,
) {
    let title_h = (32.0 / 74.0) * top;
    let font = (12.5 * s).clamp(8.0, 26.0);
    let line = (1.35 * s).max(1.0);

    fill_rect(img, 0.0, 0.0, w, title_h, theme.title, 1.0);
    if let Some(location) = header {
        let title = format!("{location} — Dolphin");
        let tw = text_width(&title, font, theme.font, Weight::Regular);
        let title_max = (w - 160.0 * s).max(48.0 * s);
        if tw <= title_max {
            draw_text(
                img,
                (w - tw) * 0.5,
                title_h * 0.5,
                &title,
                font,
                theme.text,
                1.0,
                theme.font,
                Weight::Regular,
            );
        } else {
            draw_text_clipped(
                img,
                (w - title_max) * 0.5,
                title_h * 0.5,
                title_max,
                &title,
                font,
                theme.text,
                1.0,
                theme.font,
                Weight::Regular,
            );
        }
    }
    // Breeze captions: minimize chevron, maximize square, close X.
    let close_x = w - 18.0 * s;
    caption_close(img, close_x, title_h * 0.5, s, theme.icon);
    caption_max(img, close_x - 24.0 * s, title_h * 0.5, s, theme.icon);
    chevron_down(
        img,
        close_x - 48.0 * s,
        title_h * 0.5,
        5.0 * s,
        line,
        theme.icon,
    );

    let cy = title_h + (top - title_h) * 0.5;
    fill_rect(img, 0.0, title_h, w, top - title_h, theme.toolbar, 1.0);
    chevron(img, 16.0 * s, cy, 6.0 * s, true, line, theme.icon);
    chevron(
        img,
        36.0 * s,
        cy,
        6.0 * s,
        false,
        line,
        lerp_rgb(theme.icon, theme.toolbar, 0.35),
    );
    chevron_up(img, 56.0 * s, cy, 5.5 * s, line, theme.icon);
    chevron_down(img, 68.0 * s, cy + 1.0 * s, 3.2 * s, line, theme.muted);

    // View mode.
    let vx = 84.0 * s;
    fill_round_rect(
        img,
        vx,
        cy - 12.0 * s,
        28.0 * s,
        24.0 * s,
        4.0 * s,
        lerp_rgb(theme.toolbar, theme.icon, 0.12),
        1.0,
    );
    for dy in 0..2 {
        for dx in 0..2 {
            fill_rect(
                img,
                vx + 6.0 * s + dx as f32 * 8.0 * s,
                cy - 6.0 * s + dy as f32 * 8.0 * s,
                5.0 * s,
                5.0 * s,
                theme.icon,
                0.85,
            );
        }
    }

    let loc_x = vx + 38.0 * s;
    let loc_w = (w - loc_x - 168.0 * s).max(70.0 * s);
    let loc_h = 28.0 * s;
    field(img, loc_x, cy - loc_h * 0.5, loc_w, loc_h, 4.0 * s, theme);
    chevron(img, loc_x + 14.0 * s, cy, 4.5 * s, false, line, theme.muted);
    if let Some(location) = header {
        draw_text_clipped(
            img,
            loc_x + 26.0 * s,
            cy,
            (loc_w - 34.0 * s).max(8.0),
            location,
            font,
            theme.text,
            1.0,
            theme.font,
            Weight::Regular,
        );
    }

    // Split, search, menu.
    let split = "Split";
    let split_w = text_width(split, font, theme.font, Weight::Regular);
    let split_x = w - 18.0 * s - 52.0 * s - split_w;
    fill_round_rect(
        img,
        split_x - 22.0 * s,
        cy - 12.0 * s,
        split_w + 34.0 * s,
        24.0 * s,
        4.0 * s,
        lerp_rgb(theme.toolbar, theme.icon, 0.1),
        1.0,
    );
    fill_rect(
        img,
        split_x - 14.0 * s,
        cy - 6.0 * s,
        7.0 * s,
        12.0 * s,
        theme.icon,
        0.8,
    );
    fill_rect(
        img,
        split_x - 5.0 * s,
        cy - 6.0 * s,
        7.0 * s,
        12.0 * s,
        theme.icon,
        0.8,
    );
    draw_text(
        img,
        split_x + 6.0 * s,
        cy,
        split,
        font,
        theme.text,
        1.0,
        theme.font,
        Weight::Regular,
    );
    search(img, w - 46.0 * s, cy, 6.0 * s, line, theme.icon);
    hamburger(img, w - 20.0 * s, cy, 6.0 * s, line, theme.icon);

    if side > 1.0 {
        draw_text(
            img,
            14.0 * s,
            top + 16.0 * s,
            "Places",
            (11.0 * s).clamp(7.0, 22.0),
            theme.muted,
            1.0,
            theme.font,
            Weight::Medium,
        );
        let items = [
            ("Home", true),
            ("Desktop", false),
            ("Documents", false),
            ("Downloads", false),
            ("Music", false),
            ("Pictures", false),
            ("Videos", false),
            ("Trash", false),
        ];
        paint_sidebar_at(
            img,
            side,
            top + 28.0 * s,
            content_h,
            s,
            theme,
            &items,
            false,
            header,
        );
        fill_rect(
            img,
            side - s.max(1.0),
            top,
            s.max(1.0),
            content_h,
            theme.line,
            1.0,
        );
    }

    if bottom > 0.0 {
        let sy = h - bottom * 0.5;
        draw_text(
            img,
            side + 12.0 * s,
            sy,
            "12 folders",
            font,
            theme.muted,
            1.0,
            theme.font,
            Weight::Regular,
        );
    }
}

fn paint_thunar(
    img: &mut RgbaImage,
    w: f32,
    h: f32,
    top: f32,
    side: f32,
    bottom: f32,
    content_h: f32,
    s: f32,
    theme: &Theme,
    header: Option<&str>,
) {
    let menu_h = (24.0 / 64.0) * top;
    let font = (12.5 * s).clamp(8.0, 26.0);
    let line = (1.35 * s).max(1.0);
    fill_rect(img, 0.0, 0.0, w, menu_h, theme.title, 1.0);
    let menus = ["File", "Edit", "View", "Go", "Bookmarks", "Help"];
    let mut x = 10.0 * s;
    for label in menus {
        draw_text(
            img,
            x,
            menu_h * 0.5,
            label,
            font,
            theme.text,
            1.0,
            theme.font,
            Weight::Regular,
        );
        x += text_width(label, font, theme.font, Weight::Regular) + 14.0 * s;
    }
    win_captions(img, w, menu_h * 0.5, s, theme.icon);

    let cy = menu_h + (top - menu_h) * 0.5;
    chevron(img, 16.0 * s, cy, 6.0 * s, true, line, theme.icon);
    chevron(
        img,
        36.0 * s,
        cy,
        6.0 * s,
        false,
        line,
        lerp_rgb(theme.icon, theme.toolbar, 0.35),
    );
    chevron_up(img, 56.0 * s, cy, 5.5 * s, line, theme.icon);
    home(img, 76.0 * s, cy, s, line, theme.icon);

    let field_h = 24.0 * s;
    let fx = 94.0 * s;
    let fw = (w - fx - 48.0 * s).max(60.0 * s);
    field(img, fx, cy - field_h * 0.5, fw, field_h, 3.0 * s, theme);
    if let Some(location) = header {
        draw_text_clipped(
            img,
            fx + 10.0 * s,
            cy,
            (fw - 18.0 * s).max(8.0),
            location,
            font,
            theme.text,
            1.0,
            theme.font,
            Weight::Regular,
        );
    }
    search(img, w - 22.0 * s, cy, 6.0 * s, line, theme.icon);

    if side > 1.0 {
        let items = [
            ("Home", true),
            ("Desktop", false),
            ("Documents", false),
            ("Downloads", false),
            ("File System", false),
            ("Trash", false),
        ];
        paint_sidebar(img, side, top, s, theme, &items, false, header);
        fill_rect(
            img,
            side - s.max(1.0),
            top,
            s.max(1.0),
            content_h,
            theme.line,
            1.0,
        );
    }
    if bottom > 0.0 {
        draw_text(
            img,
            side + 10.0 * s,
            h - bottom * 0.5,
            "12 items",
            font,
            theme.muted,
            1.0,
            theme.font,
            Weight::Regular,
        );
    }
}

fn paint_nemo(
    img: &mut RgbaImage,
    w: f32,
    h: f32,
    top: f32,
    side: f32,
    bottom: f32,
    content_h: f32,
    s: f32,
    theme: &Theme,
    header: Option<&str>,
) {
    let menu_h = (24.0 / 66.0) * top;
    let font = (12.5 * s).clamp(8.0, 26.0);
    let line = (1.35 * s).max(1.0);
    fill_rect(img, 0.0, 0.0, w, menu_h, theme.title, 1.0);
    let menus = ["File", "Edit", "View", "Go", "Bookmarks", "Help"];
    let mut x = 10.0 * s;
    for label in menus {
        draw_text(
            img,
            x,
            menu_h * 0.5,
            label,
            font,
            theme.text,
            1.0,
            theme.font,
            Weight::Regular,
        );
        x += text_width(label, font, theme.font, Weight::Regular) + 14.0 * s;
    }
    win_captions(img, w, menu_h * 0.5, s, theme.icon);

    let cy = menu_h + (top - menu_h) * 0.5;
    chevron(img, 16.0 * s, cy, 6.0 * s, true, line, theme.icon);
    chevron(
        img,
        36.0 * s,
        cy,
        6.0 * s,
        false,
        line,
        lerp_rgb(theme.icon, theme.toolbar, 0.35),
    );
    chevron_up(img, 56.0 * s, cy, 5.5 * s, line, theme.icon);

    let field_h = 24.0 * s;
    let fx = 74.0 * s;
    let fw = (w - fx - 78.0 * s).max(60.0 * s);
    field(img, fx, cy - field_h * 0.5, fw, field_h, 3.0 * s, theme);
    folder(img, fx + 14.0 * s, cy, s * 0.8, theme.accent);
    if let Some(location) = header {
        draw_text_clipped(
            img,
            fx + 26.0 * s,
            cy,
            (fw - 36.0 * s).max(8.0),
            location,
            font,
            theme.text,
            1.0,
            theme.font,
            Weight::Regular,
        );
    }
    search(img, w - 52.0 * s, cy, 6.0 * s, line, theme.icon);
    plus(img, w - 28.0 * s, cy, 5.0 * s, line, theme.icon);

    if side > 1.0 {
        let items = [
            ("Home", true),
            ("Desktop", false),
            ("Documents", false),
            ("Downloads", false),
            ("Computer", false),
            ("Trash", false),
        ];
        paint_sidebar(img, side, top, s, theme, &items, false, header);
        fill_rect(
            img,
            side - s.max(1.0),
            top,
            s.max(1.0),
            content_h,
            theme.line,
            1.0,
        );
    }
    if bottom > 0.0 {
        draw_text(
            img,
            side + 10.0 * s,
            h - bottom * 0.5,
            "12 items",
            font,
            theme.muted,
            1.0,
            theme.font,
            Weight::Regular,
        );
    }
}

fn paint_sidebar(
    img: &mut RgbaImage,
    side: f32,
    top: f32,
    s: f32,
    theme: &Theme,
    items: &[(&str, bool)],
    mac: bool,
    header: Option<&str>,
) {
    paint_sidebar_at(
        img,
        side,
        top + 8.0 * s,
        img.height() as f32 - top,
        s,
        theme,
        items,
        mac,
        header,
    );
}

fn paint_sidebar_at(
    img: &mut RgbaImage,
    side: f32,
    y0: f32,
    content_h: f32,
    s: f32,
    theme: &Theme,
    items: &[(&str, bool)],
    mac: bool,
    header: Option<&str>,
) {
    let font = (12.5 * s).clamp(8.0, 24.0);
    let row_h = 26.0 * s;
    let limit = y0 + content_h - 8.0 * s;
    for (i, (label, selected)) in items.iter().enumerate() {
        let label = if *selected {
            header.unwrap_or("")
        } else {
            *label
        };
        let y = y0 + i as f32 * row_h;
        if y + row_h > limit + row_h {
            break;
        }
        if y > img.height() as f32 - row_h {
            break;
        }
        if *selected {
            let sel = if mac { theme.accent } else { theme.sidebar_sel };
            fill_round_rect(
                img,
                8.0 * s,
                y,
                side - 16.0 * s,
                row_h - 2.0 * s,
                6.0 * s,
                sel,
                1.0,
            );
        }
        let fg = if *selected && (theme.dark || mac) {
            [255, 255, 255]
        } else {
            theme.text
        };
        let icon = if *selected && ((mac && !theme.dark) || theme.dark) {
            [255, 255, 255]
        } else {
            theme.accent
        };
        folder(img, 22.0 * s, y + row_h * 0.45, s * 0.72, icon);
        if !label.is_empty() {
            draw_text_clipped(
                img,
                34.0 * s,
                y + row_h * 0.45,
                side - 46.0 * s,
                label,
                font,
                fg,
                1.0,
                theme.font,
                if *selected {
                    Weight::Medium
                } else {
                    Weight::Regular
                },
            );
        }
    }
}

fn field(img: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, r: f32, theme: &Theme) {
    fill_round_rect(img, x, y, w, h, r, theme.field, 1.0);
    chrome::stroke_round_rect(img, x, y, w, h, r, 1.0, theme.field_border, 1.0);
}

fn win_captions(img: &mut RgbaImage, w: f32, cy: f32, s: f32, color: Rgb) {
    let btn = 46.0 * s;
    let start = w - 3.0 * btn;
    caption_min(img, start + 0.5 * btn, cy, s, color);
    caption_max(img, start + 1.5 * btn, cy, s, color);
    caption_close(img, start + 2.5 * btn, cy, s, color);
}
