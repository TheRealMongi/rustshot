//! Preview & Save window: review the captured image, crop it with the mouse
//! (freehand, aspect-ratio locks, or dragging inside to move which pixels are
//! kept), highlight details with a circle stroke or a box that can be
//! recoloured, moved, and resized after it is drawn, add individually styled
//! text anywhere on the screenshot or padding, then move or resize those captions,
//! resize the output, pick a filename/folder, then save / save-as /
//! copy / start a new capture.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{
    epaint::Mesh,
    text::{CCursor, CCursorRange},
    Align2, Color32, ColorImage, CornerRadius, CursorIcon, Key, Layout, Margin, Pos2, Rect,
    ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, UiBuilder, Vec2,
};
use image::RgbaImage;

use crate::annotate::{
    self, Mark, MarkStyle, COLOR_PRESETS, MAX_OPACITY, MAX_THICKNESS, MIN_MARK_SIZE, MIN_OPACITY,
    MIN_THICKNESS,
};
use crate::browser::{BrowserKind, BrowserPlatform, BROWSER_COLOR_PRESETS};
use crate::crop::{self, CropAspect, CropHandle, CropRect};
use crate::decor::{
    self, BgMode, Decor, Rgb, BORDER_PRESETS, DEFAULT_PAD, GRADIENT_PRESETS, MAX_BORDER,
    MAX_HEADER_CHARS, MAX_PAD, MAX_RADIUS, MAX_SHADOW_ANGLE, MAX_SHADOW_DEPTH, MAX_SHADOW_OPACITY,
    MAX_SHADOW_SIZE, SHADOW_PRESETS, SOLID_PRESETS,
};
use crate::filemanager::{FileManagerKind, FM_COLOR_PRESETS};
use crate::label::{
    self, LabelFont, LabelStyle, LabelWeight, TextLabel, COLOR_PRESETS as LABEL_COLORS,
    MAX_OPACITY as LABEL_MAX_OPACITY, MAX_PLATE_OPACITY as LABEL_MAX_PLATE_OPACITY,
    MAX_SIZE as LABEL_MAX_SIZE, MIN_BOX as LABEL_MIN_BOX, MIN_OPACITY as LABEL_MIN_OPACITY,
    MIN_PLATE_OPACITY as LABEL_MIN_PLATE_OPACITY, MIN_SIZE as LABEL_MIN_SIZE,
    PLATE_COLOR_PRESETS as PLATE_COLORS,
};
use crate::resolution::Resolution;
use crate::save;
use crate::theme;
use crate::theme::*;
use crate::widgets::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Region,
    Full,
    Window,
}

impl Source {
    /// Lenient parse kept for internal callers. CLI flags use `parse_cli`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn parse(s: &str) -> Source {
        Self::parse_cli(s).unwrap_or(Source::Region)
    }

    /// Parse a `--source` value. Unknown text is rejected.
    pub fn parse_cli(s: &str) -> Result<Source, String> {
        if s.eq_ignore_ascii_case("full") {
            Ok(Source::Full)
        } else if s.eq_ignore_ascii_case("region") {
            Ok(Source::Region)
        } else if s.eq_ignore_ascii_case("window") {
            Ok(Source::Window)
        } else {
            Err(format!(
                "unknown source '{s}'. Allowed values: full, region, window"
            ))
        }
    }
    fn label(self) -> &'static str {
        match self {
            Source::Region => "Region capture",
            Source::Full => "Full screen",
            Source::Window => "Window capture",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Source::Region => "Region",
            Source::Full => "Full Screen",
            Source::Window => "Window",
        }
    }
    fn accent(self) -> Color32 {
        match self {
            Source::Region => CYAN,
            Source::Full => ACCENT,
            Source::Window => SUCCESS,
        }
    }
    fn icon(self) -> Icon {
        match self {
            Source::Region => Icon::Crop,
            Source::Full => Icon::Monitor,
            Source::Window => Icon::Window,
        }
    }
}

pub struct PreviewOptions {
    pub image_path: PathBuf,
    pub source: Source,
    pub resolution: Resolution,
    pub auto_save: Option<PathBuf>,
    pub auto_exit_ms: Option<u64>,
}

#[derive(Clone, Debug)]
enum Status {
    None,
    Saved(PathBuf),
    Copied,
    Error(String),
    ConfirmOverwrite { path: PathBuf, name: String },
    ConfirmDiscard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Save,
    SaveAs,
    Copy,
    NewCapture,
    BrowseFolder,
    Close,
    DiscardNewCapture,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiscardIntent {
    Close,
    NewCapture,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutputMode {
    /// Output equals the current crop dimensions.
    Native,
    /// Output fits the crop inside a launcher resolution preset.
    Preset(Resolution),
    /// Explicit width/height entered in the size fields.
    Custom,
}

#[derive(Clone, Copy, Debug)]
enum CropDrag {
    New {
        anchor: Pos2,
        base_out: (u32, u32),
    },
    Move {
        start_crop: CropRect,
        start_pointer: Pos2,
        base_out: (u32, u32),
    },
    Resize {
        handle: CropHandle,
        start_crop: CropRect,
        base_out: (u32, u32),
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CanvasTool {
    Crop,
    Circle,
    Box,
    Text,
}

impl CanvasTool {
    fn label(self) -> &'static str {
        match self {
            CanvasTool::Crop => "Crop",
            CanvasTool::Circle => "Circle",
            CanvasTool::Box => "Box",
            CanvasTool::Text => "Text",
        }
    }

    fn is_highlight(self) -> bool {
        matches!(self, CanvasTool::Circle | CanvasTool::Box)
    }

    fn is_text(self) -> bool {
        matches!(self, CanvasTool::Text)
    }
}

const SECTION_ROW_H: f32 = 34.0;
const STYLE_PANEL_H: f32 = 134.0;
const SHADOW_PANEL_H: f32 = 151.0;
const SHADOW_OFF_H: f32 = 42.0;
const BROWSER_PANEL_H: f32 = 182.0;
const BROWSER_OFF_H: f32 = 42.0;
const FM_PANEL_H: f32 = 182.0;
const FM_OFF_H: f32 = 42.0;
const HIGHLIGHT_BOX_H: f32 = 168.0;
const HIGHLIGHT_CIRCLE_H: f32 = 138.0;
const TEXT_PANEL_H: f32 = 316.0;

fn highlight_panel_height(tool: CanvasTool) -> f32 {
    if tool.is_highlight() {
        HIGHLIGHT_BOX_H
    } else {
        HIGHLIGHT_CIRCLE_H
    }
}

fn style_summary(decor: &Decor) -> String {
    let mode = match decor.bg_mode {
        BgMode::Solid => "Solid",
        BgMode::Gradient => "Gradient",
        BgMode::Transparent => "None",
    };
    format!("Style · {mode}")
}

fn shadow_summary(decor: &Decor) -> String {
    if decor.shadow_enabled {
        "Shadow · On".to_owned()
    } else {
        "Shadow · Off".to_owned()
    }
}

fn browser_summary(decor: &Decor) -> String {
    if decor.browser_on() {
        format!("Browser · {}", decor.browser_kind.name())
    } else {
        "Browser · Off".to_owned()
    }
}

fn fm_summary(decor: &Decor) -> String {
    if decor.fm_on() {
        format!("File manager · {}", decor.fm_kind.name())
    } else {
        "File manager · Off".to_owned()
    }
}

fn text_summary(count: usize) -> String {
    if count == 0 {
        "Text".to_owned()
    } else {
        format!("Text · {count}")
    }
}

fn shadow_panel_height(enabled: bool) -> f32 {
    if enabled {
        SHADOW_PANEL_H
    } else {
        SHADOW_OFF_H
    }
}

fn browser_panel_height(enabled: bool) -> f32 {
    if enabled {
        BROWSER_PANEL_H
    } else {
        BROWSER_OFF_H
    }
}

fn fm_panel_height(enabled: bool) -> f32 {
    if enabled {
        FM_PANEL_H
    } else {
        FM_OFF_H
    }
}

fn sidebar_footer_height(compact: bool) -> f32 {
    let save_h = if compact { 44.0 } else { 48.0 };
    let row_h = if compact { 38.0 } else { 42.0 };
    let new_h = if compact { 34.0 } else { 38.0 };
    save_h + if compact { 8.0 } else { 10.0 } + row_h + if compact { 6.0 } else { 10.0 } + new_h
}

#[derive(Clone, Debug)]
enum MarkDraft {
    Freehand {
        points: Vec<(f32, f32)>,
        style: MarkStyle,
    },
    Box {
        anchor: (f32, f32),
        current: (f32, f32),
        square: bool,
        style: MarkStyle,
    },
    Ellipse {
        anchor: (f32, f32),
        current: (f32, f32),
        circle: bool,
        style: MarkStyle,
    },
}

#[derive(Clone, Debug)]
enum MarkEdit {
    Move {
        index: usize,
        start: Mark,
        start_pointer: (f32, f32),
    },
    Resize {
        index: usize,
        handle: CropHandle,
        start: Mark,
        square: bool,
    },
}

#[derive(Clone, Debug)]
enum LabelEdit {
    Move {
        index: usize,
        start_x: f32,
        start_y: f32,
        start_pointer: (f32, f32),
    },
    Resize {
        index: usize,
        handle: CropHandle,
        start: TextLabel,
    },
}

impl MarkDraft {
    fn to_mark(&self) -> Option<Mark> {
        match self {
            MarkDraft::Freehand { points, style } => {
                if annotate::freehand_is_large_enough(points) {
                    Some(Mark::Freehand {
                        points: points.clone(),
                        style: style.clamped(),
                    })
                } else {
                    None
                }
            }
            MarkDraft::Box {
                anchor,
                current,
                square,
                style,
            } => {
                let end = if *square {
                    annotate::square_end(*anchor, *current)
                } else {
                    *current
                };
                if annotate::box_is_large_enough(anchor.0, anchor.1, end.0, end.1) {
                    Some(Mark::Box {
                        x0: anchor.0,
                        y0: anchor.1,
                        x1: end.0,
                        y1: end.1,
                        style: style.clamped(),
                    })
                } else {
                    None
                }
            }
            MarkDraft::Ellipse {
                anchor,
                current,
                circle,
                style,
            } => {
                let end = if *circle {
                    annotate::square_end(*anchor, *current)
                } else {
                    *current
                };
                if annotate::box_is_large_enough(anchor.0, anchor.1, end.0, end.1) {
                    Some(Mark::Ellipse {
                        x0: anchor.0,
                        y0: anchor.1,
                        x1: end.0,
                        y1: end.1,
                        style: style.clamped(),
                    })
                } else {
                    None
                }
            }
        }
    }
}

pub struct PreviewApp {
    /// Native-resolution capture. Kept intact so cropping and resizing always
    /// start from the original pixels.
    master: RgbaImage,
    /// Texture of the full master, used by the crop canvas.
    master_tex: TextureHandle,
    /// Cached crop + resize of the master, before styling. Styling changes
    /// only re-run `Decor::apply` on this base, so sliders stay responsive.
    base_img: RgbaImage,
    base_dirty: bool,
    /// Final styled output image: crop + resize, then `Decor::apply`.
    img: RgbaImage,
    source: Source,
    folder: String,
    filename: String,
    crop: CropRect,
    crop_aspect: CropAspect,
    crop_drag: Option<CropDrag>,
    canvas_tool: CanvasTool,
    mark_style: MarkStyle,
    box_square: bool,
    circle_ellipse: bool,
    marks: Vec<Mark>,
    mark_draft: Option<MarkDraft>,
    selected_mark: Option<usize>,
    mark_edit: Option<MarkEdit>,
    labels: Vec<TextLabel>,
    label_style: LabelStyle,
    label_draft: String,
    selected_label: Option<usize>,
    label_edit: Option<LabelEdit>,
    output_mode: OutputMode,
    output_dirty: bool,
    out_w: u32,
    out_h: u32,
    width_text: String,
    height_text: String,
    aspect_locked: bool,
    decor: Decor,
    sliders: SliderState,
    style_open: bool,
    shadow_open: bool,
    browser_open: bool,
    fm_open: bool,
    text_open: bool,
    show_result: bool,
    result_tex: TextureHandle,
    output_version: u64,
    result_tex_version: u64,
    status: Status,
    just_saved: Option<PathBuf>,
    /// True after the current image was saved or copied. Cleared when the image changes.
    kept_capture: bool,
    saved_flash: Option<Instant>,
    code: Arc<Mutex<Option<i32>>>,
    auto_save: Option<PathBuf>,
    auto_exit_ms: u64,
    auto_done: bool,
    auto_code: i32,
    started: Instant,
    show_help: bool,
    discard_intent: DiscardIntent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SizeField {
    Width,
    Height,
}

struct SliderEdit {
    id: &'static str,
    edit_id: egui::Id,
    text: String,
    focus_pending: bool,
}

#[derive(Default)]
struct SliderState {
    edit: Option<SliderEdit>,
    /// Values from an edit that was committed by clicking directly into a
    /// different numeric field. Applied the next time that slider is drawn.
    pending_commits: Vec<(&'static str, String)>,
}

impl SliderState {
    fn is_editing(&self) -> bool {
        self.edit.is_some()
    }

    fn cancel(&mut self, ctx: &egui::Context) {
        if let Some(edit) = self.edit.take() {
            ctx.memory_mut(|mem| mem.surrender_focus(edit.edit_id));
        }
        ctx.request_repaint();
    }
}

fn parse_slider_value(text: &str, current: u32, max: u32) -> u32 {
    text.trim()
        .parse::<u32>()
        .map(|value| value.min(max))
        .unwrap_or(current)
}

/// Ask before closing or starting a new capture discards an image that has not
/// been saved or copied.
fn needs_discard_confirm(kept_capture: bool) -> bool {
    !kept_capture
}

fn clamp_to_crop(pos: Pos2, crop: CropRect) -> (f32, f32) {
    let x = pos.x.clamp(crop.x as f32, crop.right() as f32);
    let y = pos.y.clamp(crop.y as f32, crop.bottom() as f32);
    (x, y)
}

fn mark_view_rect(mark: &Mark, fit: Rect, master_w: u32, master_h: u32) -> Rect {
    let (x0, y0, x1, y1) = mark.bounds();
    Rect::from_two_pos(
        master_to_view(fit, master_w, master_h, x0, y0),
        master_to_view(fit, master_w, master_h, x1, y1),
    )
}

fn label_view_rect(label: &TextLabel, fit: Rect, canvas_w: u32, canvas_h: u32) -> Rect {
    let (x0, y0, x1, y1) = label.bounds(canvas_w, canvas_h);
    Rect::from_two_pos(
        canvas_to_view(fit, canvas_w, canvas_h, x0, y0),
        canvas_to_view(fit, canvas_w, canvas_h, x1, y1),
    )
}

fn mark_handle_points(bounds: Rect) -> [(CropHandle, Pos2); 8] {
    let cx = bounds.center().x;
    let cy = bounds.center().y;
    [
        (CropHandle::NW, bounds.left_top()),
        (CropHandle::NE, bounds.right_top()),
        (CropHandle::SE, bounds.right_bottom()),
        (CropHandle::SW, bounds.left_bottom()),
        (CropHandle::N, Pos2::new(cx, bounds.min.y)),
        (CropHandle::S, Pos2::new(cx, bounds.max.y)),
        (CropHandle::W, Pos2::new(bounds.min.x, cy)),
        (CropHandle::E, Pos2::new(bounds.max.x, cy)),
    ]
}

fn hit_mark_handle(pointer: Pos2, bounds: Rect, radius: f32) -> Option<CropHandle> {
    let mut best: Option<(CropHandle, f32)> = None;
    for (handle, pos) in mark_handle_points(bounds) {
        let d = pointer.distance(pos);
        if d <= radius && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((handle, d));
        }
    }
    best.map(|(handle, _)| handle)
}

fn crop_limits(crop: CropRect) -> (f32, f32, f32, f32) {
    (
        crop.x as f32,
        crop.y as f32,
        crop.right() as f32,
        crop.bottom() as f32,
    )
}

fn view_to_canvas(fit: Rect, canvas_w: u32, canvas_h: u32, pos: Pos2) -> (f32, f32) {
    let x = (pos.x - fit.min.x) / fit.width().max(0.001) * canvas_w.max(1) as f32;
    let y = (pos.y - fit.min.y) / fit.height().max(0.001) * canvas_h.max(1) as f32;
    (x, y)
}

fn canvas_to_view(fit: Rect, canvas_w: u32, canvas_h: u32, x: f32, y: f32) -> Pos2 {
    Pos2::new(
        fit.min.x + x / canvas_w.max(1) as f32 * fit.width(),
        fit.min.y + y / canvas_h.max(1) as f32 * fit.height(),
    )
}

fn master_to_view(fit: Rect, master_w: u32, master_h: u32, x: f32, y: f32) -> Pos2 {
    Pos2::new(
        fit.min.x + x / master_w.max(1) as f32 * fit.width(),
        fit.min.y + y / master_h.max(1) as f32 * fit.height(),
    )
}

fn mark_color(style: MarkStyle, alpha: f32) -> Color32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(style.color[0], style.color[1], style.color[2], a)
}

fn draft_preview_mark(draft: &MarkDraft) -> Option<Mark> {
    match draft {
        MarkDraft::Freehand { points, style } => {
            if points.is_empty() {
                None
            } else {
                Some(Mark::Freehand {
                    points: points.clone(),
                    style: style.clamped(),
                })
            }
        }
        MarkDraft::Box {
            anchor,
            current,
            square,
            style,
        } => {
            let end = if *square {
                annotate::square_end(*anchor, *current)
            } else {
                *current
            };
            Some(Mark::Box {
                x0: anchor.0,
                y0: anchor.1,
                x1: end.0,
                y1: end.1,
                style: style.clamped(),
            })
        }
        MarkDraft::Ellipse {
            anchor,
            current,
            circle,
            style,
        } => {
            let end = if *circle {
                annotate::square_end(*anchor, *current)
            } else {
                *current
            };
            Some(Mark::Ellipse {
                x0: anchor.0,
                y0: anchor.1,
                x1: end.0,
                y1: end.1,
                style: style.clamped(),
            })
        }
    }
}

fn paint_mark_overlay(
    p: &egui::Painter,
    mark: &Mark,
    fit: Rect,
    master_w: u32,
    master_h: u32,
    scale: f32,
) {
    let style = mark.style().clamped();
    let thickness = (style.thickness as f32 * scale).max(1.0);
    let stroke = Stroke::new(thickness, mark_color(style, style.stroke_alpha()));
    match mark {
        Mark::Freehand { points, .. } => {
            if points.len() == 1 {
                let c = master_to_view(fit, master_w, master_h, points[0].0, points[0].1);
                p.circle_filled(c, thickness * 0.5, mark_color(style, style.stroke_alpha()));
            } else {
                let pts: Vec<Pos2> = points
                    .iter()
                    .map(|&(x, y)| master_to_view(fit, master_w, master_h, x, y))
                    .collect();
                if style.fill && pts.len() >= 3 {
                    let mut mesh = Mesh::default();
                    let fill = mark_color(style, style.fill_alpha());
                    let mut cx = 0.0;
                    let mut cy = 0.0;
                    for pt in &pts {
                        cx += pt.x;
                        cy += pt.y;
                    }
                    let centre = Pos2::new(cx / pts.len() as f32, cy / pts.len() as f32);
                    mesh.colored_vertex(centre, fill);
                    for pt in &pts {
                        mesh.colored_vertex(*pt, fill);
                    }
                    for i in 0..pts.len() {
                        let next = if i + 1 == pts.len() { 1 } else { i + 2 };
                        mesh.add_triangle(0, (i + 1) as u32, next as u32);
                    }
                    p.add(egui::Shape::mesh(mesh));
                }
                p.add(egui::Shape::line(pts, stroke));
            }
        }
        Mark::Box { x0, y0, x1, y1, .. } => {
            let a = master_to_view(fit, master_w, master_h, *x0, *y0);
            let b = master_to_view(fit, master_w, master_h, *x1, *y1);
            let rect = Rect::from_two_pos(a, b);
            if style.fill {
                p.rect_filled(
                    rect,
                    CornerRadius::ZERO,
                    mark_color(style, style.fill_alpha()),
                );
            }
            p.rect_stroke(rect, CornerRadius::ZERO, stroke, StrokeKind::Middle);
        }
        Mark::Ellipse { x0, y0, x1, y1, .. } => {
            let a = master_to_view(fit, master_w, master_h, *x0, *y0);
            let b = master_to_view(fit, master_w, master_h, *x1, *y1);
            let rect = Rect::from_two_pos(a, b);
            let radius = rect.size() * 0.5;
            let fill = if style.fill {
                mark_color(style, style.fill_alpha())
            } else {
                Color32::TRANSPARENT
            };
            p.add(egui::Shape::Ellipse(egui::epaint::EllipseShape {
                center: rect.center(),
                radius,
                fill,
                stroke,
                angle: 0.0,
            }));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EscapeAction {
    CloseHelp,
    DismissPrompt,
    AskDiscard,
    ClosePreview,
}

/// Escape closes help or a prompt first. The discard dialog is dismissed, not confirmed.
fn escape_action(show_help: bool, status: &Status, kept_capture: bool) -> EscapeAction {
    if matches!(status, Status::ConfirmDiscard) {
        return EscapeAction::DismissPrompt;
    }
    if show_help {
        return EscapeAction::CloseHelp;
    }
    match status {
        Status::ConfirmOverwrite { .. } | Status::Error(_) => EscapeAction::DismissPrompt,
        _ if needs_discard_confirm(kept_capture) => EscapeAction::AskDiscard,
        _ => EscapeAction::ClosePreview,
    }
}

fn close_request_asks(kept_capture: bool, finishing: bool) -> bool {
    !finishing && needs_discard_confirm(kept_capture)
}

impl PreviewApp {
    fn finish(&self, ctx: &egui::Context, code: i32) {
        if let Ok(mut c) = self.code.lock() {
            *c = Some(code);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn write_image(&mut self, path: &Path) -> Result<(), String> {
        self.ensure_output();
        save::write_png(&self.img, path)
    }

    fn master_size(&self) -> (u32, u32) {
        (self.master.width(), self.master.height())
    }

    /// Dimensions available for output: the current crop in master pixels.
    fn source_size(&self) -> (u32, u32) {
        (self.crop.w.max(1), self.crop.h.max(1))
    }

    /// Final exported image dimensions: screenshot output plus styling frame.
    fn final_size(&self) -> (u32, u32) {
        self.decor.final_size(self.out_w, self.out_h)
    }

    fn invalidate_status(&mut self) {
        self.kept_capture = false;
        if matches!(
            self.status,
            Status::Saved(_) | Status::Copied | Status::ConfirmDiscard
        ) {
            self.status = Status::None;
            self.saved_flash = None;
        }
    }

    fn locked_height_for_width(&self, w: u32) -> u32 {
        let (sw, sh) = self.source_size();
        (((w as u64 * sh as u64 + sw as u64 / 2) / sw as u64) as u32).clamp(1, sh)
    }

    fn locked_width_for_height(&self, h: u32) -> u32 {
        let (sw, sh) = self.source_size();
        (((h as u64 * sw as u64 + sh as u64 / 2) / sh as u64) as u32).clamp(1, sw)
    }

    fn sync_size_text(&mut self) {
        self.width_text = self.out_w.to_string();
        self.height_text = self.out_h.to_string();
    }

    /// Crop the master and resample it to the output dimensions in one pass.
    /// Both crop and output are clamped to the native capture, so this never
    /// invents pixels or upscales.
    fn render_base(&self) -> RgbaImage {
        let (mw, mh) = self.master_size();
        let c = crop::clamp_crop(self.crop, mw, mh);
        let out_w = self.out_w.clamp(1, c.w);
        let out_h = self.out_h.clamp(1, c.h);
        if c.is_full(mw, mh) {
            Resolution::resize_to(&self.master, out_w, out_h)
        } else {
            let cropped = image::imageops::crop_imm(&self.master, c.x, c.y, c.w, c.h).to_image();
            Resolution::resize_to(&cropped, out_w, out_h)
        }
    }

    fn ensure_output(&mut self) {
        if self.output_dirty {
            if self.base_dirty {
                self.base_img = self.render_base();
                self.base_dirty = false;
            }
            let mut annotated = self.base_img.clone();
            annotate::apply(
                &mut annotated,
                &self.marks,
                crop::clamp_crop(self.crop, self.master.width(), self.master.height()),
                self.out_w,
                self.out_h,
            );
            self.img = self.decor.apply(annotated);
            label::apply(&mut self.img, &self.labels);
            self.output_dirty = false;
            self.output_version = self.output_version.wrapping_add(1);
        }
    }

    /// Upload the styled output to the result-preview texture when it changed.
    fn sync_result_texture(&mut self) {
        if self.result_tex_version == self.output_version {
            return;
        }
        let image = ColorImage::from_rgba_unmultiplied(
            [self.img.width() as usize, self.img.height() as usize],
            self.img.as_raw(),
        );
        self.result_tex.set(image, TextureOptions::LINEAR);
        self.result_tex_version = self.output_version;
    }

    /// Replace the styling options and refresh the styled output immediately.
    fn set_decor(&mut self, ctx: &egui::Context, mut decor: Decor) {
        // A screenshot can wear a browser frame or a file-manager frame, never both.
        if decor.browser_enabled && decor.fm_enabled {
            if decor.browser_enabled != self.decor.browser_enabled {
                decor.fm_enabled = false;
            } else {
                decor.browser_enabled = false;
            }
        }
        clamp_header(&mut decor.browser_header);
        clamp_header(&mut decor.fm_header);
        if self.decor == decor {
            return;
        }
        self.decor = decor;
        self.output_dirty = true;
        // Styling changes are shown live in the exact-result preview.
        self.show_result = true;
        self.invalidate_status();
        if self.crop_drag.is_none() {
            self.ensure_output();
        }
        ctx.request_repaint();
    }

    /// Output dimensions for `crop`, based on the active sizing mode.
    /// `base_out` is the output size before the crop interaction started, so
    /// dragging a crop handle back out can restore the earlier resolution.
    fn output_dims_for_crop(&self, crop_rect: CropRect, base_out: (u32, u32)) -> (u32, u32) {
        let cw = crop_rect.w.max(1);
        let ch = crop_rect.h.max(1);
        match self.output_mode {
            OutputMode::Native => (cw, ch),
            OutputMode::Preset(preset) => preset.target_size(cw, ch),
            OutputMode::Custom => {
                let box_w = base_out.0.clamp(1, cw);
                let box_h = base_out.1.clamp(1, ch);
                if self.aspect_locked {
                    let scale = (box_w as f64 / cw as f64).min(box_h as f64 / ch as f64);
                    let w = ((cw as f64 * scale).round() as u32).clamp(1, cw);
                    let h = ((ch as f64 * scale).round() as u32).clamp(1, ch);
                    (w, h)
                } else {
                    (box_w, box_h)
                }
            }
        }
    }

    /// Apply an explicit output size and sizing mode, then refresh the output.
    fn apply_output_dims(&mut self, ctx: &egui::Context, w: u32, h: u32, mode: OutputMode) {
        let (sw, sh) = self.source_size();
        let w = w.clamp(1, sw);
        let h = h.clamp(1, sh);
        let dims_changed = w != self.out_w || h != self.out_h;
        let changed = dims_changed || self.output_dirty;
        self.out_w = w;
        self.out_h = h;
        self.output_mode = mode;
        self.width_text = w.to_string();
        self.height_text = h.to_string();
        if dims_changed {
            self.base_dirty = true;
        }
        if changed {
            self.output_dirty = true;
            // Size/preset edits preview the newly rendered output immediately.
            self.show_result = true;
            self.ensure_output();
            self.invalidate_status();
        }
        ctx.request_repaint();
    }

    /// Update the crop. When `render_now` is false (while a mouse drag is in
    /// progress) the resampled output is deferred until the drag ends.
    fn set_crop(
        &mut self,
        ctx: &egui::Context,
        new_crop: CropRect,
        base_out: (u32, u32),
        render_now: bool,
    ) {
        let (mw, mh) = self.master_size();
        let new_crop = crop::clamp_crop(new_crop, mw, mh);
        if new_crop == self.crop {
            if render_now && self.output_dirty {
                self.ensure_output();
            }
            return;
        }
        self.crop = new_crop;
        let (w, h) = self.output_dims_for_crop(new_crop, base_out);
        self.out_w = w;
        self.out_h = h;
        self.width_text = w.to_string();
        self.height_text = h.to_string();
        self.base_dirty = true;
        self.output_dirty = true;
        self.invalidate_status();
        if render_now {
            self.ensure_output();
        }
        ctx.request_repaint();
    }

    fn marks_changed(&mut self, ctx: &egui::Context) {
        self.output_dirty = true;
        self.invalidate_status();
        self.ensure_output();
        ctx.request_repaint();
    }

    fn labels_changed(&mut self, ctx: &egui::Context) {
        self.output_dirty = true;
        self.invalidate_status();
        self.ensure_output();
        ctx.request_repaint();
    }

    fn undo_mark(&mut self, ctx: &egui::Context) {
        if self.mark_draft.take().is_some() {
            ctx.request_repaint();
            return;
        }
        if self.canvas_tool.is_text() {
            self.undo_label(ctx);
            return;
        }
        if self.marks.pop().is_some() {
            self.selected_mark = None;
            self.mark_edit = None;
            self.marks_changed(ctx);
            return;
        }
        self.undo_label(ctx);
    }

    fn undo_label(&mut self, ctx: &egui::Context) {
        if self.labels.pop().is_some() {
            self.selected_label = None;
            self.label_edit = None;
            self.sync_label_draft();
            self.labels_changed(ctx);
        }
    }

    fn clear_marks(&mut self, ctx: &egui::Context) {
        if self.marks.is_empty() && self.mark_draft.is_none() {
            return;
        }
        self.marks.clear();
        self.mark_draft = None;
        self.selected_mark = None;
        self.mark_edit = None;
        self.marks_changed(ctx);
    }

    fn set_canvas_tool(&mut self, ctx: &egui::Context, tool: CanvasTool) {
        if self.canvas_tool == tool {
            return;
        }
        self.canvas_tool = tool;
        self.crop_drag = None;
        self.mark_draft = None;
        self.mark_edit = None;
        self.label_edit = None;
        if tool.is_highlight() {
            self.show_result = false;
            self.selected_label = None;
        } else if tool.is_text() {
            self.selected_mark = None;
            self.show_result = true;
            self.text_open = true;
            self.ensure_output();
        } else {
            self.selected_mark = None;
            self.selected_label = None;
            self.show_result = false;
        }
        ctx.request_repaint();
    }

    fn composed_canvas(&self) -> bool {
        self.show_result || self.canvas_tool.is_text()
    }

    fn canvas_size(&self) -> (u32, u32) {
        (self.img.width().max(1), self.img.height().max(1))
    }

    fn sync_label_draft(&mut self) {
        self.label_draft = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.text.clone())
            .unwrap_or_default();
    }

    fn select_label(&mut self, index: usize) {
        let Some(label) = self.labels.get(index) else {
            self.selected_label = None;
            self.sync_label_draft();
            return;
        };
        self.selected_label = Some(index);
        self.label_style = label.style;
        self.label_draft = label.text.clone();
    }

    fn apply_label_draft(&mut self, ctx: &egui::Context) {
        label::clamp_text(&mut self.label_draft);
        let Some(index) = self
            .selected_label
            .filter(|&index| index < self.labels.len())
        else {
            return;
        };
        if self.labels[index].text != self.label_draft {
            self.labels[index].text = self.label_draft.clone();
            self.labels[index].fit_box();
            self.labels_changed(ctx);
        }
    }

    fn apply_label_style(&mut self, ctx: &egui::Context, style: LabelStyle) {
        let style = style.clamped();
        self.label_style = style;
        if let Some(index) = self
            .selected_label
            .filter(|&index| index < self.labels.len())
        {
            if self.labels[index].style != style {
                let prev = self.labels[index].style;
                self.labels[index].style = style;
                if prev.size != style.size
                    || prev.font != style.font
                    || prev.weight != style.weight
                    || prev.plate != style.plate
                {
                    self.labels[index].fit_box();
                }
                self.labels_changed(ctx);
                return;
            }
        }
        ctx.request_repaint();
    }

    fn add_label_at(&mut self, ctx: &egui::Context, x: f32, y: f32) {
        self.ensure_output();
        let (cw, ch) = self.canvas_size();
        let text = if self.label_draft.trim().is_empty() {
            "Text".to_owned()
        } else {
            self.label_draft.clone()
        };
        let mut label = TextLabel::new(text, 0.0, 0.0, self.label_style);
        label.set_pixel_origin(x, y, cw, ch);
        self.labels.push(label);
        self.select_label(self.labels.len() - 1);
        self.labels_changed(ctx);
    }

    fn delete_selected_label(&mut self, ctx: &egui::Context) {
        let Some(index) = self
            .selected_label
            .filter(|&index| index < self.labels.len())
        else {
            return;
        };
        self.labels.remove(index);
        self.selected_label = None;
        self.label_edit = None;
        self.sync_label_draft();
        self.labels_changed(ctx);
    }

    fn select_mark(&mut self, index: usize) {
        let Some(mark) = self.marks.get(index) else {
            self.selected_mark = None;
            return;
        };
        let style = mark.style();
        self.selected_mark = Some(index);
        self.mark_style.color = style.color;
        self.mark_style.thickness = style.thickness;
        self.mark_style.fill = style.fill;
    }

    fn editable_mark_index(&self) -> Option<usize> {
        self.selected_mark
            .filter(|&index| index < self.marks.len())
            .or_else(|| self.marks.len().checked_sub(1))
    }

    fn apply_mark_thickness(&mut self, ctx: &egui::Context, thickness: u32) {
        let thickness = thickness.clamp(MIN_THICKNESS, MAX_THICKNESS);
        let style_changed = self.mark_style.thickness != thickness;
        self.mark_style.thickness = thickness;
        let mut marks_changed = false;
        if let Some(index) = self.selected_mark.filter(|&index| index < self.marks.len()) {
            if self.marks[index].style().thickness != thickness {
                self.marks[index].set_thickness(thickness);
                marks_changed = true;
            }
        } else {
            for mark in &mut self.marks {
                if mark.style().thickness != thickness {
                    mark.set_thickness(thickness);
                    marks_changed = true;
                }
            }
        }
        if let Some(draft) = self.mark_draft.as_mut() {
            match draft {
                MarkDraft::Freehand { style, .. }
                | MarkDraft::Box { style, .. }
                | MarkDraft::Ellipse { style, .. } => {
                    if style.thickness != thickness {
                        style.thickness = thickness;
                        marks_changed = true;
                    }
                }
            }
        }
        if marks_changed {
            self.marks_changed(ctx);
        } else if style_changed {
            ctx.request_repaint();
        }
    }

    fn apply_mark_color(&mut self, ctx: &egui::Context, color: Rgb) {
        let style_changed = self.mark_style.color != color;
        self.mark_style.color = color;
        let mut marks_changed = false;
        if let Some(index) = self.editable_mark_index() {
            if self.marks[index].style().color != color {
                self.marks[index].set_color(color);
                marks_changed = true;
            }
        }
        if let Some(draft) = self.mark_draft.as_mut() {
            match draft {
                MarkDraft::Freehand { style, .. }
                | MarkDraft::Box { style, .. }
                | MarkDraft::Ellipse { style, .. } => {
                    if style.color != color {
                        style.color = color;
                        marks_changed = true;
                    }
                }
            }
        }
        if marks_changed {
            self.marks_changed(ctx);
        } else if style_changed {
            ctx.request_repaint();
        }
    }

    fn apply_width_edit(&mut self, ctx: &egui::Context) {
        let (sw, _) = self.source_size();
        let Ok(parsed) = self.width_text.trim().parse::<u32>() else {
            return;
        };
        let w = parsed.clamp(1, sw);
        let h = if self.aspect_locked {
            self.locked_height_for_width(w)
        } else {
            self.out_h
        };
        self.apply_output_dims(ctx, w, h, OutputMode::Custom);
    }

    fn apply_height_edit(&mut self, ctx: &egui::Context) {
        let (_, sh) = self.source_size();
        let Ok(parsed) = self.height_text.trim().parse::<u32>() else {
            return;
        };
        let h = parsed.clamp(1, sh);
        let w = if self.aspect_locked {
            self.locked_width_for_height(h)
        } else {
            self.out_w
        };
        self.apply_output_dims(ctx, w, h, OutputMode::Custom);
    }

    fn apply_preset(&mut self, ctx: &egui::Context, preset: Resolution) {
        let (sw, sh) = self.source_size();
        let (w, h) = preset.target_size(sw, sh);
        let mode = if preset == Resolution::HighRes {
            OutputMode::Native
        } else {
            OutputMode::Preset(preset)
        };
        self.apply_output_dims(ctx, w, h, mode);
    }

    fn mark_saved(&mut self, path: PathBuf) {
        if let Some(parent) = path.parent() {
            self.folder = save::pretty_folder(&parent.to_string_lossy());
        }
        if let Some(name) = path.file_name() {
            self.filename = name.to_string_lossy().to_string();
        }
        self.just_saved = Some(path.clone());
        self.saved_flash = Some(Instant::now());
        self.kept_capture = true;
        self.status = Status::Saved(path);
    }

    /// Resolve the current filename + folder into a target PNG path.
    fn resolved_target(&self) -> Result<PathBuf, String> {
        save::resolve_save_target(&self.filename, &self.folder)
    }

    fn on_save(&mut self, ctx: &egui::Context) {
        let mut path = match self.resolved_target() {
            Ok(p) => p,
            Err(e) => {
                self.status = Status::Error(e);
                return;
            }
        };

        // Saving again in this preview keeps the file already written and
        // stores the new image under the next unused name.
        if path.exists() && self.just_saved.as_deref() == Some(path.as_path()) {
            let folder = save::expand_tilde(&self.folder);
            self.filename = save::unused_filename(&folder, &save::default_filename());
            path = match self.resolved_target() {
                Ok(p) => p,
                Err(e) => {
                    self.status = Status::Error(e);
                    return;
                }
            };
        }

        // Existing file not written by this session? Ask for confirmation on
        // the next Save click, unless we're already confirming this path.
        let confirming_path = match &self.status {
            Status::ConfirmOverwrite { path, .. } => Some(path.as_path()),
            _ => None,
        };
        if save::needs_overwrite_confirm(&path, self.just_saved.as_deref(), confirming_path) {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            self.status = Status::ConfirmOverwrite { path, name };
            ctx.request_repaint();
            return;
        }

        match self.write_image(&path) {
            Ok(()) => {
                self.mark_saved(path);
            }
            Err(e) => {
                self.status = Status::Error(e);
            }
        }
        ctx.request_repaint();
    }

    fn on_save_as(&mut self, ctx: &egui::Context) {
        let folder = save::expand_tilde(&self.folder);
        let dir = if folder.is_dir() {
            folder
        } else {
            dirs::picture_dir().unwrap_or_else(|| PathBuf::from("."))
        };
        let suggested = if self.filename.trim().is_empty() {
            save::default_filename()
        } else {
            self.filename.trim().to_owned()
        };
        let chosen = rfd::FileDialog::new()
            .set_title("Save Screenshot As")
            .set_directory(&dir)
            .set_file_name(&suggested)
            .add_filter("PNG image", &["png"])
            .save_file();
        if let Some(path) = chosen {
            let path = save::ensure_png_extension(path);
            // Point Save at the chosen path so the second click overwrites
            // that file, not the previous filename/folder pair.
            if let Some(parent) = path.parent() {
                self.folder = save::pretty_folder(&parent.to_string_lossy());
            }
            if let Some(name) = path.file_name() {
                self.filename = name.to_string_lossy().to_string();
            }
            let confirming_path = match &self.status {
                Status::ConfirmOverwrite { path, .. } => Some(path.as_path()),
                _ => None,
            };
            if save::needs_overwrite_confirm(&path, self.just_saved.as_deref(), confirming_path) {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string());
                self.status = Status::ConfirmOverwrite { path, name };
                ctx.request_repaint();
                return;
            }
            match self.write_image(&path) {
                Ok(()) => self.mark_saved(path),
                Err(e) => self.status = Status::Error(e),
            }
        }
        ctx.request_repaint();
    }

    fn on_browse_folder(&mut self, ctx: &egui::Context) {
        let start = save::expand_tilde(&self.folder);
        let dir = if start.is_dir() {
            start
        } else {
            dirs::picture_dir().unwrap_or_else(|| PathBuf::from("."))
        };
        if let Some(picked) = rfd::FileDialog::new()
            .set_title("Choose Save Folder")
            .set_directory(dir)
            .pick_folder()
        {
            self.folder = save::pretty_folder(&picked.to_string_lossy());
            // Changing folders means the old target is no longer being confirmed.
            if matches!(self.status, Status::ConfirmOverwrite { .. }) {
                self.status = Status::None;
            }
        }
        ctx.request_repaint();
    }

    fn on_copy(&mut self, ctx: &egui::Context) {
        self.ensure_output();
        let prepared = save::prepare_copy(&self.img);
        let result = (|| -> Result<(), String> {
            let mut clipboard =
                arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
            clipboard
                .set_image(arboard::ImageData {
                    width: prepared.width,
                    height: prepared.height,
                    bytes: std::borrow::Cow::Borrowed(prepared.bytes),
                })
                .map_err(|e| format!("Clipboard unavailable: {e}"))
        })();
        match result {
            Ok(()) => {
                self.kept_capture = true;
                self.status = Status::Copied;
            }
            Err(e) => self.status = Status::Error(e),
        }
        ctx.request_repaint();
    }

    fn ask_discard(&mut self, ctx: &egui::Context, intent: DiscardIntent) {
        self.show_help = false;
        self.discard_intent = intent;
        self.status = Status::ConfirmDiscard;
        ctx.request_repaint();
    }

    fn dismiss_discard(&mut self, ctx: &egui::Context) {
        if matches!(self.status, Status::ConfirmDiscard) {
            self.status = Status::None;
            ctx.request_repaint();
        }
    }

    fn on_new_capture(&mut self, ctx: &egui::Context) {
        if needs_discard_confirm(self.kept_capture) {
            self.ask_discard(ctx, DiscardIntent::NewCapture);
            return;
        }
        self.finish(ctx, 20);
    }

    fn intercept_close(&mut self, ctx: &egui::Context) {
        let finishing = self.code.lock().ok().and_then(|code| *code).is_some();
        let requested = ctx.input(|i| i.viewport().close_requested());
        if requested && close_request_asks(self.kept_capture, finishing) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.ask_discard(ctx, DiscardIntent::Close);
        }
    }

    fn handle_action(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::Save => self.on_save(ctx),
            Action::SaveAs => self.on_save_as(ctx),
            Action::Copy => self.on_copy(ctx),
            Action::BrowseFolder => self.on_browse_folder(ctx),
            Action::NewCapture => self.on_new_capture(ctx),
            Action::Close => self.finish(ctx, 0),
            Action::DiscardNewCapture => self.finish(ctx, 20),
        }
    }

    // ── Painting ─────────────────────────────────────────────────────────────

    fn draw_status(&self, p: &egui::Painter, rect: Rect) {
        let (bg, border, icon_kind, icon_color, title, title_color, body): (
            Color32,
            Color32,
            Icon,
            Color32,
            &str,
            Color32,
            String,
        ) = match &self.status {
            Status::None => (
                BG2,
                BORDER_SOFT,
                Icon::Lock,
                CYAN,
                "Local only",
                TEXT_SOFT,
                "Your screenshot stays on this computer. Nothing is uploaded — save when you're ready.".to_owned(),
            ),
            Status::Saved(path) => (
                SUCCESS_BG,
                alpha(SUCCESS, 140),
                Icon::Check,
                SUCCESS,
                "Saved to disk",
                Color32::from_rgb(155, 240, 197),
                path.to_string_lossy().to_string(),
            ),
            Status::Copied => (
                Color32::from_rgb(14, 35, 45),
                alpha(CYAN, 150),
                Icon::Copy,
                CYAN,
                "Copied to clipboard",
                Color32::from_rgb(170, 228, 250),
                "Paste the image into any app. The preview stays open for saving too.".to_owned(),
            ),
            Status::Error(msg) => (
                DANGER_BG,
                alpha(DANGER, 160),
                Icon::Alert,
                DANGER,
                "Couldn't complete that",
                Color32::from_rgb(255, 185, 185),
                msg.clone(),
            ),
            Status::ConfirmOverwrite { name, .. } => (
                WARN_BG,
                alpha(WARN, 170),
                Icon::Alert,
                WARN,
                "File already exists",
                Color32::from_rgb(255, 222, 150),
                format!("Click Save PNG again to overwrite \"{name}\"."),
            ),
            Status::ConfirmDiscard => (
                WARN_BG,
                alpha(WARN, 170),
                Icon::Alert,
                WARN,
                "Capture not saved",
                Color32::from_rgb(255, 222, 150),
                "Confirm in the dialog to discard this image, or keep editing.".to_owned(),
            ),
        };

        p.rect_filled(rect, CornerRadius::same(11), bg);
        p.rect_stroke(
            rect,
            CornerRadius::same(11),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );

        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.min.x + 23.0, rect.min.y + 23.0),
            Vec2::splat(18.0),
        );
        icon(p, icon_kind, icon_rect, icon_color, 1.8);
        p.text(
            Pos2::new(rect.min.x + 40.0, rect.min.y + 23.0),
            Align2::LEFT_CENTER,
            title,
            font_semibold(13.0),
            title_color,
        );

        let clip = p.with_clip_rect(rect.shrink(1.0));
        let galley = clip.layout(
            body,
            if matches!(self.status, Status::Saved(_)) {
                font_mono(10.5)
            } else {
                font_regular(12.0)
            },
            if matches!(self.status, Status::Saved(_)) {
                TEXT_SOFT
            } else {
                MUTED
            },
            rect.width() - 28.0,
        );
        let body_pos = Pos2::new(rect.min.x + 14.0, rect.min.y + 40.0);
        if body_pos.y + galley.size().y <= rect.max.y - 4.0 {
            clip.galley(body_pos, galley, MUTED);
        } else {
            // Allow the path to wrap; clip gracefully if it exceeds the card.
            clip.galley(body_pos, galley, MUTED);
        }
    }

    /// Hidden access to egui's colour picker: the child button drives the popup
    /// while the caller paints a matching swatch on top.
    fn color_picker_slot(
        ui: &mut Ui,
        rect: Rect,
        id_salt: &'static str,
        rgb: &mut decor::Rgb,
    ) -> egui::Response {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .id_salt(id_salt)
                .layout(Layout::top_down(egui::Align::Min)),
        );
        child.spacing_mut().interact_size = rect.size();
        let visuals = child.visuals_mut();
        for v in [
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.open,
            &mut visuals.widgets.active,
        ] {
            v.corner_radius = CornerRadius::same(6);
        }
        child.color_edit_button_srgb(rgb)
    }

    /// Show keyboard focus and keep the focused control inside the sidebar scroll.
    fn mark_focus(resp: &egui::Response, p: &egui::Painter, rect: Rect, radius: u8) {
        if resp.gained_focus() {
            resp.scroll_to_me(Some(egui::Align::Center));
        }
        if resp.has_focus() {
            focus_ring(p, rect, radius);
        }
    }

    fn paint_swatch(
        p: &egui::Painter,
        rect: Rect,
        fill: decor::Rgb,
        selected: bool,
        hovered: bool,
    ) {
        let inner = rect.shrink(if selected { 2.0 } else { 1.0 });
        p.rect_filled(inner, CornerRadius::same(5), decor::color32(fill));
        let border = if selected {
            ACCENT_HOT
        } else if hovered {
            alpha(TEXT, 170)
        } else {
            alpha(BORDER, 230)
        };
        p.rect_stroke(
            inner,
            CornerRadius::same(5),
            Stroke::new(if selected { 1.4 } else { 1.0 }, border),
            StrokeKind::Inside,
        );
        if selected {
            p.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0, alpha(ACCENT_HOT, 150)),
                StrokeKind::Inside,
            );
        }
    }

    /// Paint a horizontal two-colour gradient clipped to a rounded swatch by
    /// drawing one gradient row at a time.
    fn paint_gradient_swatch(p: &egui::Painter, rect: Rect, from: decor::Rgb, to: decor::Rgb) {
        let c0 = decor::color32(from);
        let c1 = decor::color32(to);
        let radius = 4.5_f32.min(rect.height() * 0.5);
        let rows = rect.height().ceil().max(1.0) as i32;
        let rh = rect.height() / rows as f32;
        for i in 0..rows {
            let y0 = rect.min.y + i as f32 * rh;
            let y1 = y0 + rh + 0.15;
            let cy = (y0 + y1) * 0.5;
            let dy = if cy < rect.min.y + radius {
                rect.min.y + radius - cy
            } else if cy > rect.max.y - radius {
                cy - (rect.max.y - radius)
            } else {
                0.0
            };
            let inset = if dy > 0.0 {
                radius - (radius * radius - dy * dy).max(0.0).sqrt()
            } else {
                0.0
            };
            let x0 = rect.min.x + inset;
            let x1 = rect.max.x - inset;
            if x1 <= x0 {
                continue;
            }
            let mut mesh = Mesh::default();
            mesh.colored_vertex(Pos2::new(x0, y0), c0);
            mesh.colored_vertex(Pos2::new(x0, y1), c0);
            mesh.colored_vertex(Pos2::new(x1, y0), c1);
            mesh.colored_vertex(Pos2::new(x1, y1), c1);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(2, 1, 3);
            p.add(egui::Shape::mesh(mesh));
        }
    }

    fn paint_gradient_chip(
        p: &egui::Painter,
        rect: Rect,
        from: decor::Rgb,
        to: decor::Rgb,
        selected: bool,
        hovered: bool,
    ) {
        let inner = rect.shrink(if selected { 2.0 } else { 1.0 });
        Self::paint_gradient_swatch(p, inner, from, to);
        let border = if selected {
            ACCENT_HOT
        } else if hovered {
            alpha(TEXT, 170)
        } else {
            alpha(BORDER, 230)
        };
        p.rect_stroke(
            inner,
            CornerRadius::same(5),
            Stroke::new(if selected { 1.4 } else { 1.0 }, border),
            StrokeKind::Inside,
        );
        if selected {
            p.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0, alpha(ACCENT_HOT, 150)),
                StrokeKind::Inside,
            );
        }
    }

    /// A rainbow swatch with a small plus, used for custom colour pickers.
    fn paint_custom_swatch(p: &egui::Painter, rect: Rect, hovered: bool, active: bool) {
        let inner = rect.shrink(if active { 2.0 } else { 1.0 });
        let stops = [
            Color32::from_rgb(249, 115, 22),
            Color32::from_rgb(236, 72, 153),
            Color32::from_rgb(139, 92, 246),
            Color32::from_rgb(56, 189, 248),
            Color32::from_rgb(52, 211, 153),
        ];
        let radius = 4.5_f32.min(inner.height() * 0.5);
        let rows = inner.height().ceil().max(1.0) as i32;
        let rh = inner.height() / rows as f32;
        for i in 0..rows {
            let y0 = inner.min.y + i as f32 * rh;
            let y1 = y0 + rh + 0.15;
            let cy = (y0 + y1) * 0.5;
            let dy = if cy < inner.min.y + radius {
                inner.min.y + radius - cy
            } else if cy > inner.max.y - radius {
                cy - (inner.max.y - radius)
            } else {
                0.0
            };
            let inset = if dy > 0.0 {
                radius - (radius * radius - dy * dy).max(0.0).sqrt()
            } else {
                0.0
            };
            let x0 = inner.min.x + inset;
            let x1 = inner.max.x - inset;
            if x1 <= x0 {
                continue;
            }
            for (s, w) in stops.windows(2).enumerate() {
                let xa = x0 + (x1 - x0) * s as f32 / 4.0;
                let xb = x0 + (x1 - x0) * (s + 1) as f32 / 4.0;
                let mut mesh = Mesh::default();
                mesh.colored_vertex(Pos2::new(xa, y0), w[0]);
                mesh.colored_vertex(Pos2::new(xa, y1), w[0]);
                mesh.colored_vertex(Pos2::new(xb, y0), w[1]);
                mesh.colored_vertex(Pos2::new(xb, y1), w[1]);
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(2, 1, 3);
                p.add(egui::Shape::mesh(mesh));
            }
        }
        // Plus mark, with a dark halo for contrast on any gradient colour.
        let c = inner.center();
        let half = (inner.width() * 0.18).max(2.2);
        for (width, color) in [
            (3.2, Color32::from_rgba_unmultiplied(5, 8, 12, 150)),
            (1.6, Color32::WHITE),
        ] {
            p.line_segment(
                [Pos2::new(c.x - half, c.y), Pos2::new(c.x + half, c.y)],
                Stroke::new(width, color),
            );
            p.line_segment(
                [Pos2::new(c.x, c.y - half), Pos2::new(c.x, c.y + half)],
                Stroke::new(width, color),
            );
        }
        let border = if active {
            ACCENT_HOT
        } else if hovered {
            alpha(TEXT, 170)
        } else {
            alpha(BORDER, 230)
        };
        p.rect_stroke(
            inner,
            CornerRadius::same(5),
            Stroke::new(if active { 1.4 } else { 1.0 }, border),
            StrokeKind::Inside,
        );
        if active {
            p.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0, alpha(ACCENT_HOT, 150)),
                StrokeKind::Inside,
            );
        }
    }

    /// Crossed-out swatch used for the "no border" option (border width 0).
    fn paint_no_border_swatch(p: &egui::Painter, rect: Rect, selected: bool, hovered: bool) {
        let inner = rect.shrink(if selected { 2.0 } else { 1.0 });
        p.rect_filled(inner, CornerRadius::same(5), Color32::from_rgb(24, 32, 43));
        let fg = if selected {
            ACCENT_HOT
        } else if hovered {
            alpha(TEXT, 190)
        } else {
            alpha(MUTED, 220)
        };
        let icon = inner.shrink(3.0);
        p.rect_stroke(
            icon,
            CornerRadius::same(2),
            Stroke::new(1.0, alpha(fg, 170)),
            StrokeKind::Inside,
        );
        p.line_segment(
            [
                Pos2::new(icon.min.x, icon.max.y),
                Pos2::new(icon.max.x, icon.min.y),
            ],
            Stroke::new(1.6, fg),
        );
        let border = if selected {
            ACCENT_HOT
        } else if hovered {
            alpha(TEXT, 170)
        } else {
            alpha(BORDER, 230)
        };
        p.rect_stroke(
            inner,
            CornerRadius::same(5),
            Stroke::new(if selected { 1.4 } else { 1.0 }, border),
            StrokeKind::Inside,
        );
        if selected {
            p.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0, alpha(ACCENT_HOT, 150)),
                StrokeKind::Inside,
            );
        }
    }

    /// Compact labelled slider: label + value on top, track and knob below.
    /// Clicking the value turns it into an inline numeric field.
    fn decor_slider(
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        ctx: &egui::Context,
        id_salt: &'static str,
        label: &'static str,
        value: &mut u32,
        max: u32,
        suffix: &'static str,
        tip: &str,
        sliders: &mut SliderState,
    ) {
        if let Some(index) = sliders
            .pending_commits
            .iter()
            .position(|(id, _)| *id == id_salt)
        {
            let (_, text) = sliders.pending_commits.remove(index);
            *value = parse_slider_value(&text, *value, max);
        }
        let top_cy = rect.min.y + 7.0;
        let shown = format!("{value}{suffix}");
        let value_w = p
            .layout_no_wrap(shown.clone(), font_mono(9.0), TEXT)
            .size()
            .x
            .max(30.0);
        let value_rect = Rect::from_min_max(
            Pos2::new(rect.max.x - value_w - 8.0, rect.min.y),
            Pos2::new(rect.max.x + 2.0, rect.min.y + 18.0),
        );
        let slider_rect = Rect::from_min_max(
            Pos2::new(rect.min.x, rect.min.y + 18.0),
            Pos2::new(rect.max.x, rect.max.y),
        );
        let resp = ui.interact(
            slider_rect,
            ui.scope_id().with(id_salt),
            Sense::click_and_drag(),
        );
        let editing = sliders.edit.as_ref().is_some_and(|e| e.id == id_salt);
        let value_resp = if editing {
            None
        } else {
            let resp = ui.interact(
                value_rect,
                ui.scope_id().with((id_salt, "value_hit")),
                Sense::click(),
            );
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::Text);
            }
            if resp.clicked() {
                if let Some(prev) = sliders.edit.take() {
                    ctx.memory_mut(|mem| mem.surrender_focus(prev.edit_id));
                    if prev.id != id_salt {
                        sliders.pending_commits.push((prev.id, prev.text));
                    }
                }
                let edit_id = ui.scope_id().with((id_salt, "value_edit"));
                sliders.edit = Some(SliderEdit {
                    id: id_salt,
                    edit_id,
                    text: value.to_string(),
                    focus_pending: true,
                });
                ctx.request_repaint();
            }
            Some(resp)
        };

        let mut commit_value: Option<u32> = None;
        if editing {
            let current = *value;
            let ed = sliders.edit.as_mut().expect("editing slider has state");
            let edit_id = ed.edit_id;
            let field_w = (p
                .layout_no_wrap(format!("{max}{suffix}"), font_mono(10.0), TEXT)
                .size()
                .x
                .max(30.0)
                + 20.0)
                .min(rect.width().max(40.0) - 4.0);
            let field_rect = Rect::from_min_max(
                Pos2::new(rect.max.x - field_w, rect.min.y - 1.0),
                Pos2::new(rect.max.x + 1.0, rect.min.y + 19.0),
            );
            if ed.focus_pending {
                ui.memory_mut(|mem| mem.request_focus(edit_id));
                let mut state = egui::TextEdit::load_state(ctx, edit_id).unwrap_or_default();
                let end = CCursor::new(ed.text.chars().count());
                state
                    .cursor
                    .set_char_range(Some(CCursorRange::two(CCursor::new(0), end)));
                state.store(ctx, edit_id);
                ed.focus_pending = false;
            }
            p.rect_filled(field_rect, CornerRadius::same(5), BG0);
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(field_rect)
                    .id_salt((id_salt, "value_edit_ui"))
                    .layout(Layout::centered_and_justified(egui::Direction::TopDown)),
            );
            child.set_clip_rect(field_rect.intersect(ui.clip_rect()));
            child.spacing_mut().interact_size = field_rect.size();
            child.spacing_mut().button_padding = Vec2::new(4.0, 0.0);
            let te = egui::TextEdit::singleline(&mut ed.text)
                .id(edit_id)
                .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(4, 0)))
                .font(font_mono(10.0))
                .text_color(TEXT)
                .desired_width(field_rect.width())
                .min_size(field_rect.size())
                .char_limit(5)
                .clip_text(true)
                .align(Align2::RIGHT_CENTER)
                .suffix(suffix);
            let edit_resp = child.add(te);
            let border = if edit_resp.has_focus() {
                ACCENT
            } else if edit_resp.hovered() {
                alpha(ACCENT, 150)
            } else {
                BORDER_SOFT
            };
            p.rect_stroke(
                field_rect,
                CornerRadius::same(5),
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
            if edit_resp.changed() {
                ed.text.retain(|c| c.is_ascii_digit());
            }
            let enter = edit_resp.has_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
            if edit_resp.lost_focus() || enter {
                commit_value = Some(parse_slider_value(&ed.text, current, max));
            }
        }
        if let Some(new_value) = commit_value {
            *value = new_value;
            sliders.edit = None;
            ctx.request_repaint();
        }

        if resp.hovered() || resp.dragged() {
            ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        let track = Rect::from_min_max(
            Pos2::new(rect.min.x + 3.0, rect.min.y + 26.0),
            Pos2::new(rect.max.x - 3.0, rect.min.y + 30.0),
        );
        if (resp.clicked() || resp.dragged()) && max > 0 {
            if let Some(pos) =
                ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()))
            {
                let t = ((pos.x - track.min.x) / track.width()).clamp(0.0, 1.0);
                let new_value = (t * max as f32).round() as u32;
                if new_value != *value {
                    *value = new_value;
                }
            }
        }
        let active = resp.hovered() || resp.dragged();
        p.text(
            Pos2::new(rect.min.x, top_cy),
            Align2::LEFT_CENTER,
            label,
            font_mono(8.0),
            MUTED,
        );
        if !editing {
            let value_hover = value_resp.as_ref().is_some_and(|r| r.hovered());
            p.text(
                Pos2::new(rect.max.x, top_cy),
                Align2::RIGHT_CENTER,
                format!("{value}{suffix}"),
                font_mono(9.0),
                if value_hover || active || *value > 0 {
                    if value_hover {
                        ACCENT_HOT
                    } else {
                        TEXT
                    }
                } else {
                    MUTED
                },
            );
        }
        p.rect_filled(track, CornerRadius::same(2), BG0);
        let fraction = if max == 0 {
            0.0
        } else {
            (*value as f32 / max as f32).clamp(0.0, 1.0)
        };
        let knob_x = track.min.x + track.width() * fraction;
        if fraction > 0.0 {
            let fill = Rect::from_min_max(track.min, Pos2::new(knob_x, track.max.y));
            p.rect_filled(
                fill,
                CornerRadius::same(2),
                if active { ACCENT_HOT } else { ACCENT },
            );
        }
        if active {
            p.circle_filled(Pos2::new(knob_x, track.center().y), 7.0, alpha(ACCENT, 45));
        }
        p.circle_filled(
            Pos2::new(knob_x, track.center().y),
            5.0,
            if active {
                ACCENT_HOT
            } else {
                Color32::from_rgb(230, 237, 246)
            },
        );
        Self::mark_focus(&resp, p, rect, 8);
        if let Some(value_resp) = value_resp {
            let _ = value_resp.on_hover_text("Click to type an exact value");
        }
        let _ = resp.on_hover_text(format!("{tip}\nClick the value to type a number."));
    }

    fn draw_highlight_panel(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        ctx: &egui::Context,
    ) {
        p.rect_filled(rect, CornerRadius::same(12), BG2);
        p.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );
        let x0 = rect.min.x + 12.0;
        let x1 = rect.max.x - 12.0;
        let y0 = rect.min.y + 10.0;

        let label = "HIGHLIGHT";
        let label_galley = p.layout_no_wrap(label.to_owned(), font_mono(8.5), MUTED);
        p.galley(
            Pos2::new(x0, y0 + 11.0 - label_galley.size().y / 2.0),
            label_galley.clone(),
            MUTED,
        );

        let undo_w = 46.0;
        let clear_w = 46.0;
        let clear_rect = Rect::from_min_size(Pos2::new(x1 - clear_w, y0), Vec2::new(clear_w, 22.0));
        let undo_rect = Rect::from_min_size(
            Pos2::new(clear_rect.min.x - 6.0 - undo_w, y0),
            Vec2::new(undo_w, 22.0),
        );
        let can_edit = !self.marks.is_empty() || self.mark_draft.is_some();
        if self.paint_text_chip(
            ui,
            p,
            ctx,
            undo_rect,
            "highlight_panel_undo",
            "Undo",
            can_edit,
            "Undo the last highlight mark",
        ) {
            self.undo_mark(ctx);
        }
        if self.paint_text_chip(
            ui,
            p,
            ctx,
            clear_rect,
            "highlight_panel_clear",
            "Clear",
            can_edit,
            "Remove every highlight mark",
        ) {
            self.clear_marks(ctx);
        }

        let tools = [CanvasTool::Circle, CanvasTool::Box];
        let tool_gap = 4.0;
        let tool_w = ((x1 - x0) - tool_gap) / 2.0;
        let mut clicked_tool = None;
        for (i, tool) in tools.into_iter().enumerate() {
            let chip = Rect::from_min_size(
                Pos2::new(x0 + i as f32 * (tool_w + tool_gap), y0 + 28.0),
                Vec2::new(tool_w, 22.0),
            );
            let id = ui.scope_id().with(("highlight_tool", tool.label()));
            let resp = ui.interact(chip, id, Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let selected = self.canvas_tool == tool;
            let (fill, border, fg) = choice_colors(selected, resp.hovered());
            p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
            if !selected {
                p.rect_stroke(
                    chip,
                    CornerRadius::same(pill_radius(chip.height())),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
            let icon_kind = if tool == CanvasTool::Box {
                Icon::BoxMark
            } else {
                Icon::Pen
            };
            let g = p.layout_no_wrap(tool.label().to_owned(), font_semibold(10.0), fg);
            let icon_size = 12.0;
            let content_w = icon_size + 5.0 + g.size().x;
            let content_x = chip.center().x - content_w / 2.0;
            icon(
                p,
                icon_kind,
                Rect::from_center_size(
                    Pos2::new(content_x + icon_size / 2.0, chip.center().y),
                    Vec2::splat(icon_size),
                ),
                fg,
                1.3,
            );
            p.galley(
                Pos2::new(
                    content_x + icon_size + 5.0,
                    chip.center().y - g.size().y / 2.0,
                ),
                g,
                fg,
            );
            Self::mark_focus(&resp, p, chip, 6);
            let tip = match tool {
                CanvasTool::Crop => "Crop the screenshot",
                CanvasTool::Circle => {
                    "Circle a detail. Freehand draws a stroke; Ellipse drags a shape"
                }
                CanvasTool::Box => "Draw a box. Freehand sets any size; Square locks equal sides",
                CanvasTool::Text => "Place and style text on the screenshot or padding",
            };
            if resp.on_hover_text(tip).clicked() {
                clicked_tool = Some(tool);
            }
        }
        if let Some(tool) = clicked_tool {
            self.set_canvas_tool(ctx, tool);
        }

        let slider_y = y0 + 56.0;
        let slider_w = ((x1 - x0) - 10.0) / 2.0;
        let mut thickness = self.mark_style.thickness;
        let mut opacity = self.mark_style.opacity;
        Self::decor_slider(
            ui,
            p,
            Rect::from_min_size(Pos2::new(x0, slider_y), Vec2::new(slider_w, 36.0)),
            ctx,
            "highlight_thickness",
            "THICKNESS",
            &mut thickness,
            MAX_THICKNESS,
            "px",
            "Stroke thickness for the selected highlight, or every mark if none is selected",
            &mut self.sliders,
        );
        Self::decor_slider(
            ui,
            p,
            Rect::from_min_size(
                Pos2::new(x0 + slider_w + 10.0, slider_y),
                Vec2::new(slider_w, 36.0),
            ),
            ctx,
            "highlight_opacity",
            "OPACITY",
            &mut opacity,
            MAX_OPACITY,
            "%",
            "Stroke opacity for new highlight marks",
            &mut self.sliders,
        );
        thickness = thickness.clamp(MIN_THICKNESS, MAX_THICKNESS);
        opacity = opacity.clamp(MIN_OPACITY, MAX_OPACITY);
        let selected_thickness = self
            .selected_mark
            .and_then(|index| self.marks.get(index))
            .map(|mark| mark.style().thickness);
        if thickness != self.mark_style.thickness
            || selected_thickness.is_some_and(|value| value != thickness)
            || (selected_thickness.is_none()
                && self
                    .marks
                    .iter()
                    .any(|mark| mark.style().thickness != thickness))
        {
            self.apply_mark_thickness(ctx, thickness);
        }
        if opacity != self.mark_style.opacity {
            self.mark_style.opacity = opacity;
            ctx.request_repaint();
        }

        let swatch_y = y0 + 98.0;
        let swatch_gap = 5.0;
        let swatch = ((x1 - x0) - swatch_gap * (COLOR_PRESETS.len() as f32 - 1.0))
            / COLOR_PRESETS.len() as f32;
        for (i, preset) in COLOR_PRESETS.iter().enumerate() {
            let chip = Rect::from_min_size(
                Pos2::new(x0 + i as f32 * (swatch + swatch_gap), swatch_y),
                Vec2::new(swatch, 18.0),
            );
            let id = ui.scope_id().with(("highlight_color", preset.name));
            let resp = ui.interact(chip, id, Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let shown_color = self
                .editable_mark_index()
                .and_then(|index| self.marks.get(index))
                .map(|mark| mark.style().color)
                .unwrap_or(self.mark_style.color);
            let selected = shown_color == preset.color;
            Self::paint_swatch(p, chip, preset.color, selected, resp.hovered());
            Self::mark_focus(&resp, p, chip, 5);
            if resp
                .on_hover_text(format!("{} · recolour the highlight", preset.name))
                .clicked()
            {
                self.apply_mark_color(ctx, preset.color);
            }
        }

        if self.canvas_tool.is_highlight() {
            let box_y = y0 + 124.0;
            let box_gap = 4.0;
            let box_w = ((x1 - x0) - box_gap * 3.0) / 4.0;
            let circle = self.canvas_tool == CanvasTool::Circle;
            let box_opts = if circle {
                [
                    (
                        "Freehand",
                        !self.circle_ellipse,
                        "Draw a freehand circle stroke",
                    ),
                    (
                        "Ellipse",
                        self.circle_ellipse,
                        "Drag an ellipse. Shift locks a perfect circle",
                    ),
                    (
                        "Outline",
                        !self.mark_style.fill,
                        "Draw the circle as an outline",
                    ),
                    (
                        "Fill",
                        self.mark_style.fill,
                        "Fill the circle with a translucent wash",
                    ),
                ]
            } else {
                [
                    (
                        "Freehand",
                        !self.box_square,
                        "Drag a box to any width and height",
                    ),
                    (
                        "Square",
                        self.box_square,
                        "Lock box drags to a square. Shift also locks a square",
                    ),
                    (
                        "Outline",
                        !self.mark_style.fill,
                        "Draw the box as an outline",
                    ),
                    (
                        "Fill",
                        self.mark_style.fill,
                        "Fill the box with a translucent wash",
                    ),
                ]
            };
            for (i, (text, selected, tip)) in box_opts.into_iter().enumerate() {
                let chip = Rect::from_min_size(
                    Pos2::new(x0 + i as f32 * (box_w + box_gap), box_y),
                    Vec2::new(box_w, 22.0),
                );
                let id = ui.scope_id().with(("highlight_shape", text, circle));
                let resp = ui.interact(chip, id, Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let (fill, border, fg) = choice_colors(selected, resp.hovered());
                p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
                if !selected {
                    p.rect_stroke(
                        chip,
                        CornerRadius::same(pill_radius(chip.height())),
                        Stroke::new(1.0, border),
                        StrokeKind::Inside,
                    );
                }
                let g = p.layout_no_wrap(text.to_owned(), font_semibold(10.0), fg);
                p.galley(
                    Pos2::new(
                        chip.center().x - g.size().x / 2.0,
                        chip.center().y - g.size().y / 2.0,
                    ),
                    g,
                    fg,
                );
                Self::mark_focus(&resp, p, chip, 6);
                if resp.on_hover_text(tip).clicked() {
                    match text {
                        "Freehand" => {
                            if circle {
                                self.circle_ellipse = false;
                                self.set_canvas_tool(ctx, CanvasTool::Circle);
                            } else {
                                self.box_square = false;
                                self.set_canvas_tool(ctx, CanvasTool::Box);
                            }
                        }
                        "Ellipse" => {
                            self.circle_ellipse = true;
                            self.set_canvas_tool(ctx, CanvasTool::Circle);
                        }
                        "Square" => {
                            self.box_square = true;
                            self.set_canvas_tool(ctx, CanvasTool::Box);
                        }
                        "Outline" => self.mark_style.fill = false,
                        "Fill" => self.mark_style.fill = true,
                        _ => {}
                    }
                    ctx.request_repaint();
                }
            }
        }
    }

    fn draw_style_panel(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        ctx: &egui::Context,
    ) {
        p.rect_filled(rect, CornerRadius::same(12), BG2);
        p.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );
        let x0 = rect.min.x + 12.0;
        let x1 = rect.max.x - 12.0;
        let y0 = rect.min.y + 10.0;
        let mut new = self.decor.clone();

        // Header row: STYLE label, background-mode segmented control, Reset.
        let label = "STYLE";
        let label_galley = p.layout_no_wrap(label.to_owned(), font_mono(8.5), MUTED);
        p.galley(
            Pos2::new(x0, y0 + 11.0 - label_galley.size().y / 2.0),
            label_galley.clone(),
            MUTED,
        );
        let reset_w = 46.0;
        let reset_rect = Rect::from_min_size(Pos2::new(x1 - reset_w, y0), Vec2::new(reset_w, 22.0));
        let mode_x = x0 + label_galley.size().x + 8.0;
        let mode_end = reset_rect.min.x - 8.0;
        let mode_gap = 3.0;
        let mode_w = ((mode_end - mode_x - mode_gap * 2.0) / 3.0).max(24.0);
        let solid_tip = if new.pad == 0 {
            format!("Solid colour background — adds {DEFAULT_PAD} px padding")
        } else {
            "Solid colour background".to_owned()
        };
        let gradient_tip = if new.pad == 0 {
            format!("Two-colour gradient background — adds {DEFAULT_PAD} px padding")
        } else {
            "Two-colour gradient background".to_owned()
        };
        let modes = [
            (BgMode::Solid, "Solid", solid_tip),
            (BgMode::Gradient, "Gradient", gradient_tip),
            (
                BgMode::Transparent,
                "None",
                "No background colour — padding stays transparent".to_owned(),
            ),
        ];
        for (i, (mode, text, tip)) in modes.into_iter().enumerate() {
            let chip = Rect::from_min_size(
                Pos2::new(mode_x + i as f32 * (mode_w + mode_gap), y0),
                Vec2::new(mode_w, 22.0),
            );
            let id = ui.scope_id().with(("decor_bg_mode", text));
            let resp = ui.interact(chip, id, Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let selected = new.bg_mode == mode;
            let (fill, border, fg) = choice_colors(selected, resp.hovered());
            p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
            if !selected {
                p.rect_stroke(
                    chip,
                    CornerRadius::same(pill_radius(chip.height())),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
            let g = p.layout_no_wrap(text.to_owned(), font_semibold(10.0), fg);
            p.galley(
                Pos2::new(
                    chip.center().x - g.size().x / 2.0,
                    chip.center().y - g.size().y / 2.0,
                ),
                g,
                fg,
            );
            Self::mark_focus(&resp, p, chip, 6);
            if resp.on_hover_text(tip).clicked() {
                new.bg_mode = mode;
                new.apply_default_background_padding();
            }
        }

        let reset_active = new != Decor::default();
        let reset_resp = ui.interact(
            reset_rect,
            ui.scope_id().with("decor_reset"),
            Sense::click(),
        );
        if reset_resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        let (rfill, rborder, rfg) = if reset_resp.hovered() && reset_active {
            (BG3, alpha(ACCENT, 130), TEXT)
        } else {
            (BG3, BORDER_SOFT, if reset_active { MUTED } else { FAINT })
        };
        p.rect_filled(
            reset_rect,
            CornerRadius::same(pill_radius(reset_rect.height())),
            rfill,
        );
        p.rect_stroke(
            reset_rect,
            CornerRadius::same(pill_radius(reset_rect.height())),
            Stroke::new(1.0, rborder),
            StrokeKind::Inside,
        );
        let rg = p.layout_no_wrap("Reset".to_owned(), font_semibold(10.0), rfg);
        p.galley(
            Pos2::new(
                reset_rect.center().x - rg.size().x / 2.0,
                reset_rect.center().y - rg.size().y / 2.0,
            ),
            rg,
            rfg,
        );
        Self::mark_focus(&reset_resp, p, reset_rect, 6);
        if reset_resp
            .on_hover_text("Reset background, rounding and border")
            .clicked()
        {
            new = Decor::default();
        }

        // Background colour row.
        let sw_y = y0 + 28.0;
        match new.bg_mode {
            BgMode::Solid => {
                let item = 21.0;
                let gap = 3.0;
                for (i, preset) in SOLID_PRESETS.iter().enumerate() {
                    let sr = Rect::from_min_size(
                        Pos2::new(x0 + i as f32 * (item + gap), sw_y),
                        Vec2::splat(item),
                    );
                    let resp =
                        ui.interact(sr, ui.scope_id().with(("decor_solid", i)), Sense::click());
                    if resp.hovered() {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let selected = new.solid == preset.color;
                    Self::paint_swatch(p, sr, preset.color, selected, resp.hovered());
                    Self::mark_focus(&resp, p, sr, 5);
                    let tip = if new.pad == 0 {
                        format!(
                            "{} · {} — adds {DEFAULT_PAD} px padding",
                            preset.name,
                            decor::hex(preset.color)
                        )
                    } else {
                        format!("{} · {}", preset.name, decor::hex(preset.color))
                    };
                    if resp.on_hover_text(tip).clicked() {
                        new.solid = preset.color;
                        new.apply_default_background_padding();
                    }
                }
                let custom_rect = Rect::from_min_size(
                    Pos2::new(x0 + SOLID_PRESETS.len() as f32 * (item + gap), sw_y),
                    Vec2::splat(item),
                );
                let resp =
                    Self::color_picker_slot(ui, custom_rect, "decor_solid_custom", &mut new.solid);
                let custom_changed = resp.changed();
                let hovered = resp.hovered();
                if hovered {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                Self::mark_focus(&resp, p, custom_rect, 5);
                let custom_tip = if new.pad == 0 {
                    format!(
                        "Custom colour · {} — adds {DEFAULT_PAD} px padding",
                        decor::hex(new.solid)
                    )
                } else {
                    format!("Custom colour · {}", decor::hex(new.solid))
                };
                let _ = resp.on_hover_text(custom_tip);
                let active_custom = !SOLID_PRESETS.iter().any(|p| p.color == new.solid);
                Self::paint_custom_swatch(p, custom_rect, hovered, active_custom);
                if custom_changed {
                    new.apply_default_background_padding();
                }
            }
            BgMode::Gradient => {
                let chip_w = 32.0;
                let chip_h = 21.0;
                let gap = 4.0;
                for (i, preset) in GRADIENT_PRESETS.iter().enumerate() {
                    let cr = Rect::from_min_size(
                        Pos2::new(x0 + i as f32 * (chip_w + gap), sw_y),
                        Vec2::new(chip_w, chip_h),
                    );
                    let resp =
                        ui.interact(cr, ui.scope_id().with(("decor_grad", i)), Sense::click());
                    if resp.hovered() {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let selected = new.grad_from == preset.from && new.grad_to == preset.to;
                    Self::paint_gradient_chip(
                        p,
                        cr,
                        preset.from,
                        preset.to,
                        selected,
                        resp.hovered(),
                    );
                    Self::mark_focus(&resp, p, cr, 5);
                    let tip = if new.pad == 0 {
                        format!(
                            "{} · {} → {} — adds {DEFAULT_PAD} px padding",
                            preset.name,
                            decor::hex(preset.from),
                            decor::hex(preset.to)
                        )
                    } else {
                        format!(
                            "{} · {} → {}",
                            preset.name,
                            decor::hex(preset.from),
                            decor::hex(preset.to)
                        )
                    };
                    if resp.on_hover_text(tip).clicked() {
                        new.grad_from = preset.from;
                        new.grad_to = preset.to;
                        new.apply_default_background_padding();
                    }
                }
                let p1 = Rect::from_min_size(Pos2::new(x0 + 220.0, sw_y), Vec2::splat(21.0));
                let p2 = Rect::from_min_size(Pos2::new(x0 + 245.0, sw_y), Vec2::splat(21.0));
                let resp1 = Self::color_picker_slot(ui, p1, "decor_grad_from", &mut new.grad_from);
                let grad_from_changed = resp1.changed();
                if resp1.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let resp1 = resp1.on_hover_text(format!(
                    "Custom gradient start · {}\nClick to pick a colour",
                    decor::hex(new.grad_from)
                ));
                let resp2 = Self::color_picker_slot(ui, p2, "decor_grad_to", &mut new.grad_to);
                let grad_to_changed = resp2.changed();
                if resp2.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let resp2 = resp2.on_hover_text(format!(
                    "Custom gradient end · {}\nClick to pick a colour",
                    decor::hex(new.grad_to)
                ));
                if grad_from_changed || grad_to_changed {
                    new.apply_default_background_padding();
                }
                let custom_selected = !GRADIENT_PRESETS
                    .iter()
                    .any(|g| g.from == new.grad_from && g.to == new.grad_to);
                Self::paint_swatch(p, p1, new.grad_from, custom_selected, resp1.hovered());
                Self::paint_swatch(p, p2, new.grad_to, custom_selected, resp2.hovered());
                Self::mark_focus(&resp1, p, p1, 5);
                Self::mark_focus(&resp2, p, p2, 5);
            }
            BgMode::Transparent => {
                let chk = Rect::from_min_size(Pos2::new(x0, sw_y), Vec2::splat(21.0));
                p.rect_filled(chk, CornerRadius::same(5), BG1);
                let inner = chk.shrink(2.0);
                let cell = inner.width() / 4.0;
                for j in 0..4 {
                    for i in 0..4 {
                        if (i + j) % 2 == 0 {
                            let r = Rect::from_min_size(
                                Pos2::new(
                                    inner.min.x + i as f32 * cell,
                                    inner.min.y + j as f32 * cell,
                                ),
                                Vec2::splat(cell + 0.2),
                            );
                            p.rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(45, 56, 72));
                        }
                    }
                }
                p.rect_stroke(
                    chk,
                    CornerRadius::same(5),
                    Stroke::new(1.0, BORDER_SOFT),
                    StrokeKind::Inside,
                );
                p.text(
                    Pos2::new(x0 + 30.0, sw_y + 10.5),
                    Align2::LEFT_CENTER,
                    "Transparent · PNG keeps alpha",
                    font_regular(11.0),
                    MUTED,
                );
            }
        }

        // Padding, corner radius, and border thickness.
        let sl_y = y0 + 56.0;
        let sl_gap = 10.0;
        let sl_w = (x1 - x0 - sl_gap * 2.0) / 3.0;
        let col = |i: usize| {
            Rect::from_min_size(
                Pos2::new(x0 + i as f32 * (sl_w + sl_gap), sl_y),
                Vec2::new(sl_w, 36.0),
            )
        };
        Self::decor_slider(
            ui,
            p,
            col(0),
            ctx,
            "decor_pad",
            "PADDING",
            &mut new.pad,
            MAX_PAD,
            "px",
            "Background padding around the bordered card (pixels per side, beyond shadow room)",
            &mut self.sliders,
        );
        Self::decor_slider(
            ui,
            p,
            col(1),
            ctx,
            "decor_radius",
            "CORNERS",
            &mut new.radius,
            MAX_RADIUS,
            "px",
            "Round the screenshot corners",
            &mut self.sliders,
        );
        Self::decor_slider(
            ui,
            p,
            col(2),
            ctx,
            "decor_border",
            "BORDER",
            &mut new.border_w,
            MAX_BORDER,
            "px",
            "Border thickness around the screenshot",
            &mut self.sliders,
        );

        // Border colour row: colour presets, no-border option, custom picker.
        let by = y0 + 98.0;
        let row_cy = by + 10.5;
        p.text(
            Pos2::new(x0, row_cy),
            Align2::LEFT_CENTER,
            "BORDER",
            font_mono(8.5),
            MUTED,
        );
        let bx = x0 + 38.0;
        let item = 21.0;
        let gap = 3.0;
        for (i, preset) in BORDER_PRESETS.iter().enumerate() {
            let sr = Rect::from_min_size(
                Pos2::new(bx + i as f32 * (item + gap), by),
                Vec2::splat(item),
            );
            let resp = ui.interact(
                sr,
                ui.scope_id().with(("decor_border_color", i)),
                Sense::click(),
            );
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let selected = new.border_w > 0 && new.border_color == preset.color;
            Self::paint_swatch(p, sr, preset.color, selected, resp.hovered());
            let tip = if new.border_w == 0 {
                format!(
                    "{} · {} — click to add a 4 px border",
                    preset.name,
                    decor::hex(preset.color)
                )
            } else {
                format!("{} · {}", preset.name, decor::hex(preset.color))
            };
            Self::mark_focus(&resp, p, sr, 5);
            if resp.on_hover_text(tip).clicked() {
                new.border_color = preset.color;
                if new.border_w == 0 {
                    new.border_w = 4;
                }
            }
        }
        let after_presets = bx + BORDER_PRESETS.len() as f32 * (item + gap);
        let none_rect = Rect::from_min_size(Pos2::new(after_presets, by), Vec2::splat(item));
        let none_resp = ui.interact(
            none_rect,
            ui.scope_id().with("decor_border_none"),
            Sense::click(),
        );
        if none_resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        Self::paint_no_border_swatch(p, none_rect, new.border_w == 0, none_resp.hovered());
        let none_tip = if new.border_w == 0 {
            "No border — the screenshot sits directly on the background"
        } else {
            "No border — removes the border (width 0) and its reserved space"
        };
        Self::mark_focus(&none_resp, p, none_rect, 5);
        if none_resp.on_hover_text(none_tip).clicked() {
            new.border_w = 0;
        }
        let custom_rect =
            Rect::from_min_size(Pos2::new(after_presets + item + gap, by), Vec2::splat(item));
        let resp = Self::color_picker_slot(
            ui,
            custom_rect,
            "decor_border_custom",
            &mut new.border_color,
        );
        let custom_changed = resp.changed();
        if resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        let resp = resp.on_hover_text(format!(
            "Custom border colour · {}\nClick to pick a colour",
            decor::hex(new.border_color)
        ));
        let custom_active =
            new.border_w > 0 && !BORDER_PRESETS.iter().any(|c| c.color == new.border_color);
        Self::paint_custom_swatch(p, custom_rect, resp.hovered(), custom_active);
        Self::mark_focus(&resp, p, custom_rect, 5);
        if custom_changed && new.border_w == 0 {
            new.border_w = 4;
        }

        if new != self.decor {
            self.set_decor(ctx, new);
        }
    }

    /// Drop shadow panel: on/off, blur size, depth, angle, opacity and colour.
    fn draw_shadow_panel(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        ctx: &egui::Context,
    ) {
        p.rect_filled(rect, CornerRadius::same(12), BG2);
        p.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );
        let x0 = rect.min.x + 12.0;
        let x1 = rect.max.x - 12.0;
        let y0 = rect.min.y + 10.0;
        let mut new = self.decor.clone();

        // Header row: SHADOW label + Off/On segmented toggle.
        let label_g = p.layout_no_wrap("SHADOW".to_owned(), font_mono(8.5), MUTED);
        p.galley(
            Pos2::new(x0, y0 + 11.0 - label_g.size().y / 2.0),
            label_g.clone(),
            MUTED,
        );
        let chip_w = 42.0;
        let chip_gap = 3.0;
        let chip_x = x0 + label_g.size().x + 8.0;
        for (i, (on, text, tip)) in [
            (false, "Off", "Turn off the drop shadow"),
            (true, "On", "Cast a soft drop shadow behind the screenshot"),
        ]
        .into_iter()
        .enumerate()
        {
            let chip = Rect::from_min_size(
                Pos2::new(chip_x + i as f32 * (chip_w + chip_gap), y0),
                Vec2::new(chip_w, 22.0),
            );
            let id = ui.scope_id().with(("shadow_toggle", text));
            let resp = ui.interact(chip, id, Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let selected = new.shadow_enabled == on;
            let (fill, border, fg) = choice_colors(selected, resp.hovered());
            p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
            if !selected {
                p.rect_stroke(
                    chip,
                    CornerRadius::same(pill_radius(chip.height())),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
            let g = p.layout_no_wrap(text.to_owned(), font_semibold(10.0), fg);
            p.galley(
                Pos2::new(
                    chip.center().x - g.size().x / 2.0,
                    chip.center().y - g.size().y / 2.0,
                ),
                g,
                fg,
            );
            Self::mark_focus(&resp, p, chip, 6);
            if resp.on_hover_text(tip).clicked() {
                new.shadow_enabled = on;
            }
        }

        if self.decor.shadow_enabled {
            // Size + depth, then angle + opacity.
            let sl_gap = 10.0;
            let sl_w = (x1 - x0 - sl_gap) / 2.0;
            let slider_rect = |row_y: f32, i: usize| {
                Rect::from_min_size(
                    Pos2::new(x0 + i as f32 * (sl_w + sl_gap), row_y),
                    Vec2::new(sl_w, 36.0),
                )
            };
            let row1 = y0 + 28.0;
            let row2 = y0 + 68.0;
            Self::decor_slider(
                ui,
                p,
                slider_rect(row1, 0),
                ctx,
                "shadow_size",
                "SIZE",
                &mut new.shadow_size,
                MAX_SHADOW_SIZE,
                "px",
                "Shadow softness and spread around the screenshot (falloff pixels)",
                &mut self.sliders,
            );
            Self::decor_slider(
                ui,
                p,
                slider_rect(row1, 1),
                ctx,
                "shadow_depth",
                "DEPTH",
                &mut new.shadow_depth,
                MAX_SHADOW_DEPTH,
                "px",
                "How far the shadow is offset from the screenshot",
                &mut self.sliders,
            );
            Self::decor_slider(
                ui,
                p,
                slider_rect(row2, 0),
                ctx,
                "shadow_angle",
                "ANGLE",
                &mut new.shadow_angle,
                MAX_SHADOW_ANGLE,
                "°",
                "Direction the shadow is cast: 0° right · 90° down · 180° left · 270° up",
                &mut self.sliders,
            );
            Self::decor_slider(
                ui,
                p,
                slider_rect(row2, 1),
                ctx,
                "shadow_opacity",
                "OPACITY",
                &mut new.shadow_opacity,
                MAX_SHADOW_OPACITY,
                "%",
                "Shadow opacity",
                &mut self.sliders,
            );

            // Shadow colour row.
            let color_y = y0 + 112.0;
            let cg = p.layout_no_wrap("COLOUR".to_owned(), font_mono(8.5), MUTED);
            p.galley(
                Pos2::new(x0, color_y + 10.5 - cg.size().y / 2.0),
                cg.clone(),
                MUTED,
            );
            let bx = x0 + cg.size().x + 8.0;
            let item = 21.0;
            let gap = 4.0;
            for (i, preset) in SHADOW_PRESETS.iter().enumerate() {
                let sr = Rect::from_min_size(
                    Pos2::new(bx + i as f32 * (item + gap), color_y),
                    Vec2::splat(item),
                );
                let resp = ui.interact(sr, ui.scope_id().with(("shadow_color", i)), Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let selected = new.shadow_color == preset.color;
                Self::paint_swatch(p, sr, preset.color, selected, resp.hovered());
                Self::mark_focus(&resp, p, sr, 5);
                if resp
                    .on_hover_text(format!("{} · {}", preset.name, decor::hex(preset.color)))
                    .clicked()
                {
                    new.shadow_color = preset.color;
                }
            }
            let custom_rect = Rect::from_min_size(
                Pos2::new(bx + SHADOW_PRESETS.len() as f32 * (item + gap), color_y),
                Vec2::splat(item),
            );
            let resp = Self::color_picker_slot(
                ui,
                custom_rect,
                "shadow_color_custom",
                &mut new.shadow_color,
            );
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let resp = resp.on_hover_text(format!(
                "Custom shadow colour · {}\nClick to pick a colour",
                decor::hex(new.shadow_color)
            ));
            let custom_active = !SHADOW_PRESETS.iter().any(|c| c.color == new.shadow_color);
            Self::paint_custom_swatch(p, custom_rect, resp.hovered(), custom_active);
            Self::mark_focus(&resp, p, custom_rect, 5);

            // Moving any shadow parameter while it is off turns the shadow on so
            // the change is immediately visible in the preview.
            let params_changed = new.shadow_size != self.decor.shadow_size
                || new.shadow_depth != self.decor.shadow_depth
                || new.shadow_angle != self.decor.shadow_angle
                || new.shadow_opacity != self.decor.shadow_opacity
                || new.shadow_color != self.decor.shadow_color;
            if params_changed {
                new.shadow_enabled = true;
            }
        }

        if new != self.decor {
            self.set_decor(ctx, new);
        }
    }

    /// Browser window mockup panel: on/off, browser, OS chrome style, colour, header.
    fn draw_browser_panel(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        ctx: &egui::Context,
    ) {
        p.rect_filled(rect, CornerRadius::same(12), BG2);
        p.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );
        let x0 = rect.min.x + 12.0;
        let x1 = rect.max.x - 12.0;
        let y0 = rect.min.y + 10.0;
        let mut new = self.decor.clone();

        // Header row: BROWSER label + Off/On segmented toggle.
        let label_g = p.layout_no_wrap("BROWSER".to_owned(), font_mono(8.5), MUTED);
        p.galley(
            Pos2::new(x0, y0 + 11.0 - label_g.size().y / 2.0),
            label_g.clone(),
            MUTED,
        );
        let toggle_w = 42.0;
        let toggle_gap = 3.0;
        let toggle_x = x0 + label_g.size().x + 8.0;
        for (i, (on, text, tip)) in [
            (false, "Off", "Remove the browser window mockup"),
            (true, "On", "Wrap the screenshot in a browser window mockup. Turns off the file-manager mockup."),
        ]
        .into_iter()
        .enumerate()
        {
            let chip = Rect::from_min_size(
                Pos2::new(toggle_x + i as f32 * (toggle_w + toggle_gap), y0),
                Vec2::new(toggle_w, 22.0),
            );
            let id = ui.scope_id().with(("browser_toggle", text));
            let resp = ui.interact(chip, id, Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let selected = new.browser_enabled == on;
            let (fill, border, fg) = choice_colors(selected, resp.hovered());
            p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
            if !selected {
                p.rect_stroke(
                    chip,
                    CornerRadius::same(pill_radius(chip.height())),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
            let g = p.layout_no_wrap(text.to_owned(), font_semibold(10.0), fg);
            p.galley(
                Pos2::new(chip.center().x - g.size().x / 2.0, chip.center().y - g.size().y / 2.0),
                g,
                fg,
            );
            Self::mark_focus(&resp, p, chip, 6);
            if resp.on_hover_text(tip).clicked() {
                new.browser_enabled = on;
                if on {
                    new.fm_enabled = false;
                }
            }
        }
        if self.decor.browser_enabled {
            // Browser picker: 4-column grid of popular browsers.
            let grid_gap = 4.0;
            let chip_w = ((x1 - x0) - grid_gap * 3.0) / 4.0;
            let chip_h = 22.0;
            for (i, kind) in BrowserKind::ALL.iter().copied().enumerate() {
                let col = i % 4;
                let row = i / 4;
                let chip = Rect::from_min_size(
                    Pos2::new(
                        x0 + col as f32 * (chip_w + grid_gap),
                        y0 + 28.0 + row as f32 * (chip_h + 3.0),
                    ),
                    Vec2::new(chip_w, chip_h),
                );
                let id = ui.scope_id().with(("browser_kind", kind.name()));
                let resp = ui.interact(chip, id, Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let selected = new.browser_enabled && new.browser_kind == kind;
                let (fill, border, fg) = choice_colors(selected, resp.hovered());
                p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
                if !selected {
                    p.rect_stroke(
                        chip,
                        CornerRadius::same(pill_radius(chip.height())),
                        Stroke::new(1.0, border),
                        StrokeKind::Inside,
                    );
                }
                let g = p.layout_no_wrap(kind.name().to_owned(), font_semibold(9.5), fg);
                p.galley(
                    Pos2::new(
                        chip.center().x - g.size().x / 2.0,
                        chip.center().y - g.size().y / 2.0,
                    ),
                    g,
                    fg,
                );
                let tip = format!(
                    "{} window mockup · default colour {}",
                    kind.name(),
                    decor::hex(kind.default_color())
                );
                Self::mark_focus(&resp, p, chip, 6);
                if resp.on_hover_text(tip).clicked() {
                    if new.browser_kind != kind {
                        new.browser_kind = kind;
                        new.browser_color = kind.default_color();
                    }
                    new.browser_enabled = true;
                    new.fm_enabled = false;
                }
            }

            // OS chrome style: Windows / macOS / Linux.
            let sys_y = y0 + 81.0;
            let sys_label = p.layout_no_wrap("SYSTEM".to_owned(), font_mono(8.5), MUTED);
            p.galley(
                Pos2::new(x0, sys_y + 11.0 - sys_label.size().y / 2.0),
                sys_label.clone(),
                MUTED,
            );
            let sys_x = x0 + sys_label.size().x + 8.0;
            let sys_gap = 3.0;
            let sys_w = ((x1 - sys_x) - sys_gap * 2.0) / 3.0;
            for (i, plat) in BrowserPlatform::ALL.iter().copied().enumerate() {
                let chip = Rect::from_min_size(
                    Pos2::new(sys_x + i as f32 * (sys_w + sys_gap), sys_y),
                    Vec2::new(sys_w, 22.0),
                );
                let id = ui.scope_id().with(("browser_platform", plat.name()));
                let resp = ui.interact(chip, id, Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let selected = new.browser_enabled && new.browser_platform == plat;
                let (fill, border, fg) = choice_colors(selected, resp.hovered());
                p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
                if !selected {
                    p.rect_stroke(
                        chip,
                        CornerRadius::same(pill_radius(chip.height())),
                        Stroke::new(1.0, border),
                        StrokeKind::Inside,
                    );
                }
                let g = p.layout_no_wrap(plat.name().to_owned(), font_semibold(9.5), fg);
                p.galley(
                    Pos2::new(
                        chip.center().x - g.size().x / 2.0,
                        chip.center().y - g.size().y / 2.0,
                    ),
                    g,
                    fg,
                );
                let tip = format!("{} window controls and tab layout", plat.name());
                Self::mark_focus(&resp, p, chip, 6);
                if resp.on_hover_text(tip).clicked() {
                    new.browser_platform = plat;
                    new.browser_enabled = true;
                    new.fm_enabled = false;
                }
            }

            // Browser colour: known browser/neutral presets + custom picker.
            let color_y = y0 + 112.0;
            let cg = p.layout_no_wrap("COLOUR".to_owned(), font_mono(8.5), MUTED);
            p.galley(
                Pos2::new(x0, color_y + 10.5 - cg.size().y / 2.0),
                cg.clone(),
                MUTED,
            );
            let bx = x0 + cg.size().x + 8.0;
            // Fit the preset swatches plus the custom picker inside the panel.
            let swatch_count = BROWSER_COLOR_PRESETS.len() as f32 + 1.0;
            let avail = (x1 - bx).max(1.0);
            let gap = if avail >= swatch_count * 21.0 + (swatch_count - 1.0) * 3.0 {
                3.0
            } else {
                ((avail - swatch_count * 21.0) / (swatch_count - 1.0)).clamp(1.0, 3.0)
            };
            let item = if avail >= swatch_count * 21.0 + (swatch_count - 1.0) * gap {
                21.0
            } else {
                ((avail - (swatch_count - 1.0) * gap) / swatch_count).clamp(14.0, 21.0)
            };
            for (i, preset) in BROWSER_COLOR_PRESETS.iter().enumerate() {
                let sr = Rect::from_min_size(
                    Pos2::new(bx + i as f32 * (item + gap), color_y),
                    Vec2::splat(item),
                );
                let resp =
                    ui.interact(sr, ui.scope_id().with(("browser_color", i)), Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let selected = new.browser_color == preset.color;
                Self::paint_swatch(p, sr, preset.color, selected, resp.hovered());
                Self::mark_focus(&resp, p, sr, 5);
                if resp
                    .on_hover_text(format!("{} · {}", preset.name, decor::hex(preset.color)))
                    .clicked()
                {
                    new.browser_color = preset.color;
                    new.browser_enabled = true;
                    new.fm_enabled = false;
                }
            }
            let custom_rect = Rect::from_min_size(
                Pos2::new(
                    bx + BROWSER_COLOR_PRESETS.len() as f32 * (item + gap),
                    color_y,
                ),
                Vec2::splat(item),
            );
            let resp = Self::color_picker_slot(
                ui,
                custom_rect,
                "browser_color_custom",
                &mut new.browser_color,
            );
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let resp = resp.on_hover_text(format!(
                "Custom browser colour · {}\nClick to pick a colour",
                decor::hex(new.browser_color)
            ));
            // Keep the response alive for hover painting, and re-check changes
            // after the popover closes (egui updates the value in place).
            let resp_hovered = resp.hovered();
            Self::mark_focus(&resp, p, custom_rect, 5);
            let _ = resp;
            let custom_active = !BROWSER_COLOR_PRESETS
                .iter()
                .any(|c| c.color == new.browser_color);
            Self::paint_custom_swatch(p, custom_rect, resp_hovered, custom_active);
            if new.browser_color != self.decor.browser_color {
                new.browser_enabled = true;
                new.fm_enabled = false;
            }

            // Header row: optional, editable address / tab title.
            let header_changed = self.draw_mockup_header(
                ui,
                p,
                ctx,
                x0,
                x1,
                y0 + 143.0,
                "browser_header",
                &mut new.browser_header_enabled,
                &mut new.browser_header,
                "example.com",
                "Show the address and tab title",
                "Hide the address and tab title",
            );
            if header_changed {
                new.browser_enabled = true;
                new.fm_enabled = false;
            }
        }

        if new != self.decor {
            self.set_decor(ctx, new);
        }
    }

    /// File-manager window mockup panel: on/off, file manager, layout, colour, header.
    fn draw_fm_panel(&mut self, ui: &mut Ui, p: &egui::Painter, rect: Rect, ctx: &egui::Context) {
        p.rect_filled(rect, CornerRadius::same(12), BG2);
        p.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );
        let x0 = rect.min.x + 12.0;
        let x1 = rect.max.x - 12.0;
        let y0 = rect.min.y + 10.0;
        let mut new = self.decor.clone();

        // Header row: FILE MGR label + Off / On toggle.
        let label_g = p.layout_no_wrap("FILE MGR".to_owned(), font_mono(8.5), MUTED);
        p.galley(
            Pos2::new(x0, y0 + 11.0 - label_g.size().y / 2.0),
            label_g.clone(),
            MUTED,
        );
        let toggle_w = 42.0;
        let toggle_gap = 3.0;
        let toggle_x = x0 + label_g.size().x + 8.0;
        for (i, (on, text, tip)) in [
            (false, "Off", "Remove the file-manager window mockup"),
            (true,  "On",  "Wrap the screenshot in a file-manager window mockup. Turns off the browser mockup."),
        ]
        .into_iter()
        .enumerate()
        {
            let chip = Rect::from_min_size(
                Pos2::new(toggle_x + i as f32 * (toggle_w + toggle_gap), y0),
                Vec2::new(toggle_w, 22.0),
            );
            let id = ui.scope_id().with(("fm_toggle", text));
            let resp = ui.interact(chip, id, Sense::click());
            if resp.hovered() { ctx.set_cursor_icon(CursorIcon::PointingHand); }
            let selected = new.fm_enabled == on;
            let (fill, border, fg) = choice_colors(selected, resp.hovered());
            p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
            if !selected {
                p.rect_stroke(chip, CornerRadius::same(pill_radius(chip.height())), Stroke::new(1.0, border), StrokeKind::Inside);
            }
            let g = p.layout_no_wrap(text.to_owned(), font_semibold(10.0), fg);
            p.galley(Pos2::new(chip.center().x - g.size().x / 2.0, chip.center().y - g.size().y / 2.0), g, fg);
            Self::mark_focus(&resp, p, chip, 6);
            if resp.on_hover_text(tip).clicked() {
                new.fm_enabled = on;
                if on {
                    new.browser_enabled = false;
                }
            }
        }

        if self.decor.fm_enabled {
            // File-manager picker: 3-column grid (6 options → 2 rows of 3).
            let grid_gap = 4.0;
            let chip_w = ((x1 - x0) - grid_gap * 2.0) / 3.0;
            let chip_h = 22.0;
            for (i, kind) in FileManagerKind::ALL.iter().copied().enumerate() {
                let col = i % 3;
                let row = i / 3;
                let chip = Rect::from_min_size(
                    Pos2::new(
                        x0 + col as f32 * (chip_w + grid_gap),
                        y0 + 28.0 + row as f32 * (chip_h + 3.0),
                    ),
                    Vec2::new(chip_w, chip_h),
                );
                let id = ui.scope_id().with(("fm_kind", kind.name()));
                let resp = ui.interact(chip, id, Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let selected = new.fm_enabled && new.fm_kind == kind;
                let (fill, border, fg) = choice_colors(selected, resp.hovered());
                p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
                if !selected {
                    p.rect_stroke(
                        chip,
                        CornerRadius::same(pill_radius(chip.height())),
                        Stroke::new(1.0, border),
                        StrokeKind::Inside,
                    );
                }
                let g = p.layout_no_wrap(kind.name().to_owned(), font_semibold(9.5), fg);
                p.galley(
                    Pos2::new(
                        chip.center().x - g.size().x / 2.0,
                        chip.center().y - g.size().y / 2.0,
                    ),
                    g,
                    fg,
                );
                let tip = format!(
                    "{} window mockup · default colour {}",
                    kind.name(),
                    decor::hex(kind.default_color())
                );
                Self::mark_focus(&resp, p, chip, 6);
                if resp.on_hover_text(tip).clicked() {
                    if new.fm_kind != kind {
                        new.fm_kind = kind;
                        new.fm_color = kind.default_color();
                    }
                    new.fm_enabled = true;
                    new.browser_enabled = false;
                }
            }

            // Layout: full window with sidebar, or a streamlined frame.
            let layout_y = y0 + 81.0;
            let layout_label = p.layout_no_wrap("LAYOUT".to_owned(), font_mono(8.5), MUTED);
            p.galley(
                Pos2::new(x0, layout_y + 11.0 - layout_label.size().y / 2.0),
                layout_label.clone(),
                MUTED,
            );
            let layout_x = x0 + layout_label.size().x + 8.0;
            let layout_gap = 3.0;
            let layout_w = ((x1 - layout_x) - layout_gap) / 2.0;
            for (i, (minimal, text, tip)) in [
                (
                    false,
                    "Full",
                    "Sidebar and status bar, matching the file manager",
                ),
                (
                    true,
                    "Minimal",
                    "Streamlined frame without the sidebar or status bar",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let chip = Rect::from_min_size(
                    Pos2::new(layout_x + i as f32 * (layout_w + layout_gap), layout_y),
                    Vec2::new(layout_w, 22.0),
                );
                let id = ui.scope_id().with(("fm_layout", text));
                let resp = ui.interact(chip, id, Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let selected = new.fm_enabled && new.fm_minimal == minimal;
                let (fill, border, fg) = choice_colors(selected, resp.hovered());
                p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
                if !selected {
                    p.rect_stroke(
                        chip,
                        CornerRadius::same(pill_radius(chip.height())),
                        Stroke::new(1.0, border),
                        StrokeKind::Inside,
                    );
                }
                let g = p.layout_no_wrap(text.to_owned(), font_semibold(9.5), fg);
                p.galley(
                    Pos2::new(
                        chip.center().x - g.size().x / 2.0,
                        chip.center().y - g.size().y / 2.0,
                    ),
                    g,
                    fg,
                );
                Self::mark_focus(&resp, p, chip, 6);
                if resp.on_hover_text(tip).clicked() {
                    new.fm_minimal = minimal;
                    new.fm_enabled = true;
                    new.browser_enabled = false;
                }
            }

            // Colour row: presets + custom picker.
            let color_y = y0 + 112.0;
            let cg = p.layout_no_wrap("COLOUR".to_owned(), font_mono(8.5), MUTED);
            p.galley(
                Pos2::new(x0, color_y + 10.5 - cg.size().y / 2.0),
                cg.clone(),
                MUTED,
            );
            let bx = x0 + cg.size().x + 8.0;
            let swatch_count = FM_COLOR_PRESETS.len() as f32 + 1.0;
            let avail = (x1 - bx).max(1.0);
            let gap = if avail >= swatch_count * 21.0 + (swatch_count - 1.0) * 3.0 {
                3.0
            } else {
                ((avail - swatch_count * 21.0) / (swatch_count - 1.0)).clamp(1.0, 3.0)
            };
            let item = if avail >= swatch_count * 21.0 + (swatch_count - 1.0) * gap {
                21.0
            } else {
                ((avail - (swatch_count - 1.0) * gap) / swatch_count).clamp(14.0, 21.0)
            };
            for (i, preset) in FM_COLOR_PRESETS.iter().enumerate() {
                let sr = Rect::from_min_size(
                    Pos2::new(bx + i as f32 * (item + gap), color_y),
                    Vec2::splat(item),
                );
                let resp = ui.interact(sr, ui.scope_id().with(("fm_color", i)), Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let selected = new.fm_color == preset.color;
                Self::paint_swatch(p, sr, preset.color, selected, resp.hovered());
                Self::mark_focus(&resp, p, sr, 5);
                if resp
                    .on_hover_text(format!("{} · {}", preset.name, decor::hex(preset.color)))
                    .clicked()
                {
                    new.fm_color = preset.color;
                    new.fm_enabled = true;
                    new.browser_enabled = false;
                }
            }
            let custom_rect = Rect::from_min_size(
                Pos2::new(bx + FM_COLOR_PRESETS.len() as f32 * (item + gap), color_y),
                Vec2::splat(item),
            );
            let resp =
                Self::color_picker_slot(ui, custom_rect, "fm_color_custom", &mut new.fm_color);
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let resp = resp.on_hover_text(format!(
                "Custom file-manager colour · {}\nClick to pick a colour",
                decor::hex(new.fm_color)
            ));
            let resp_hovered = resp.hovered();
            Self::mark_focus(&resp, p, custom_rect, 5);
            let _ = resp;
            let custom_active = !FM_COLOR_PRESETS.iter().any(|c| c.color == new.fm_color);
            Self::paint_custom_swatch(p, custom_rect, resp_hovered, custom_active);
            if new.fm_color != self.decor.fm_color {
                new.fm_enabled = true;
                new.browser_enabled = false;
            }

            // Header row: optional, editable title / location.
            let header_changed = self.draw_mockup_header(
                ui,
                p,
                ctx,
                x0,
                x1,
                y0 + 143.0,
                "fm_header",
                &mut new.fm_header_enabled,
                &mut new.fm_header,
                "Documents",
                "Show the window title and location",
                "Hide the window title and location",
            );
            if header_changed {
                new.fm_enabled = true;
                new.browser_enabled = false;
            }
        }

        if new != self.decor {
            self.set_decor(ctx, new);
        }
    }

    /// Off/On plus an editable header field. Returns true when the user changed it.
    fn draw_mockup_header(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        ctx: &egui::Context,
        x0: f32,
        x1: f32,
        y: f32,
        id: &str,
        enabled: &mut bool,
        text: &mut String,
        hint: &str,
        on_tip: &str,
        off_tip: &str,
    ) -> bool {
        let mut changed = false;
        let chip_h = 28.0;
        let label_g = p.layout_no_wrap("HEADER".to_owned(), font_mono(8.5), MUTED);
        p.galley(
            Pos2::new(x0, y + chip_h / 2.0 - label_g.size().y / 2.0),
            label_g.clone(),
            MUTED,
        );
        let toggle_w = 36.0;
        let toggle_gap = 3.0;
        let toggle_x = x0 + label_g.size().x + 8.0;
        for (i, (on, chip_text, tip)) in [(false, "Off", off_tip), (true, "On", on_tip)]
            .into_iter()
            .enumerate()
        {
            let chip = Rect::from_min_size(
                Pos2::new(toggle_x + i as f32 * (toggle_w + toggle_gap), y),
                Vec2::new(toggle_w, chip_h),
            );
            let resp = ui.interact(chip, ui.scope_id().with((id, chip_text)), Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let selected = *enabled == on;
            let (fill, border, fg) = choice_colors(selected, resp.hovered());
            p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
            if !selected {
                p.rect_stroke(
                    chip,
                    CornerRadius::same(pill_radius(chip.height())),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
            let g = p.layout_no_wrap(chip_text.to_owned(), font_semibold(10.0), fg);
            p.galley(
                Pos2::new(
                    chip.center().x - g.size().x / 2.0,
                    chip.center().y - g.size().y / 2.0,
                ),
                g,
                fg,
            );
            Self::mark_focus(&resp, p, chip, 6);
            if resp.on_hover_text(tip).clicked() && *enabled != on {
                *enabled = on;
                changed = true;
            }
        }

        let field_x = toggle_x + 2.0 * (toggle_w + toggle_gap) + 6.0;
        let field = Rect::from_min_size(
            Pos2::new(field_x, y),
            Vec2::new((x1 - field_x).max(48.0), chip_h),
        );
        p.rect_filled(field, CornerRadius::same(6), BG0);
        let before = text.clone();
        // The theme minimum control height is 36px. A 28px header field must
        // lower that floor, otherwise the edit box grows past the painted input.
        // egui still paints this 11px text about 2px below the field center, so
        // the edit host is nudged up and clipped to the painted input.
        let font = font_regular(11.0);
        let text_color = if *enabled { TEXT } else { MUTED };
        let edit_rect = field.translate(Vec2::new(0.0, -2.0));
        let edit_id = ui.scope_id().with((id, "header_field")).with("edit");
        // Click focuses the text edit. Keep this hit target out of the Tab order
        // so the edit itself is the stop that matches the painted field.
        let field_hit = ui.interact(field, ui.scope_id().with((id, "header_hit")), Sense::CLICK);
        if field_hit.clicked() {
            ui.memory_mut(|mem| mem.request_focus(edit_id));
        }
        if field_hit.hovered() {
            ctx.set_cursor_icon(CursorIcon::Text);
        }
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(edit_rect)
                .id_salt((id, "header_field"))
                .layout(Layout::centered_and_justified(egui::Direction::TopDown)),
        );
        child.set_clip_rect(field.intersect(ui.clip_rect()));
        child.spacing_mut().interact_size = field.size();
        child.spacing_mut().button_padding = Vec2::new(8.0, 0.0);
        let te = egui::TextEdit::singleline(text)
            .id(edit_id)
            .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(8, 0)))
            .font(font.clone())
            .text_color(text_color)
            .desired_width(field.width())
            .min_size(field.size())
            .clip_text(true)
            .align(Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new(hint).font(font).color(MUTED));
        let resp = child.add(te);
        if resp.hovered() || field_hit.hovered() {
            ctx.set_cursor_icon(CursorIcon::Text);
        }
        let border = if resp.has_focus() {
            ACCENT
        } else if resp.hovered() || field_hit.hovered() {
            alpha(ACCENT, 150)
        } else {
            BORDER_SOFT
        };
        p.rect_stroke(
            field,
            CornerRadius::same(6),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        clamp_header(text);
        if *text != before {
            *enabled = true;
            changed = true;
        }
        changed
    }

    fn dimension_field(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        field: SizeField,
    ) -> egui::Response {
        p.rect_filled(rect, CornerRadius::same(9), BG0);
        let vpad = (((rect.height() - 22.0) * 0.5).round() as i8).clamp(4, 12);
        let field_frame = egui::Frame::NONE.inner_margin(Margin {
            left: 25,
            right: 8,
            top: vpad,
            bottom: vpad,
        });
        let (id_salt, prefix, text) = match field {
            SizeField::Width => ("output_width", "W", &mut self.width_text),
            SizeField::Height => ("output_height", "H", &mut self.height_text),
        };
        let te = egui::TextEdit::singleline(text)
            .id(ui.scope_id().with(id_salt))
            .frame(field_frame)
            .font(font_mono(12.5))
            .text_color(TEXT)
            .desired_width(rect.width() - 33.0)
            .char_limit(5)
            .clip_text(true)
            .align(Align2::LEFT_CENTER);
        let resp = ui.put(rect, te);

        // Paint the axis prefix after the text edit so it stays crisp over BG0.
        p.text(
            Pos2::new(rect.min.x + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            prefix,
            font_mono(9.0),
            MUTED,
        );

        let focused = resp.has_focus();
        if focused {
            p.rect_stroke(
                rect.expand(2.0),
                CornerRadius::same(11),
                Stroke::new(1.5, alpha(ACCENT, 45)),
                StrokeKind::Inside,
            );
        }
        let border = if focused {
            ACCENT
        } else if resp.hovered() {
            alpha(ACCENT, 150)
        } else {
            BORDER
        };
        p.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        resp
    }

    fn draw_output_panel(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        ctx: &egui::Context,
        compact: bool,
    ) {
        let (source_w, source_h) = self.source_size();
        p.rect_filled(rect, CornerRadius::same(12), BG2);
        p.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );

        let pad_x = 12.0;
        let x0 = rect.min.x + pad_x;
        let x1 = rect.max.x - pad_x;
        let inner_w = x1 - x0;
        let label_cy = rect.min.y + if compact { 12.0 } else { 13.0 };
        p.text(
            Pos2::new(x0, label_cy),
            Align2::LEFT_CENTER,
            "IMAGE SIZE",
            font_mono(8.5),
            MUTED,
        );
        p.text(
            Pos2::new(x1, label_cy),
            Align2::RIGHT_CENTER,
            format!("CROP {source_w} × {source_h}"),
            font_mono(8.5),
            MUTED,
        );

        let field_y = rect.min.y + if compact { 23.0 } else { 24.0 };
        let field_h = if compact { 34.0 } else { 35.0 };
        let lock_w = 34.0;
        let lock_gap = 8.0;
        let sep_w = 20.0;
        let field_w = ((inner_w - lock_w - lock_gap - sep_w) / 2.0).floor();
        let w_rect = Rect::from_min_size(Pos2::new(x0, field_y), Vec2::new(field_w, field_h));
        let h_rect = Rect::from_min_size(
            Pos2::new(w_rect.max.x + sep_w, field_y),
            Vec2::new(field_w, field_h),
        );
        let lock_rect =
            Rect::from_min_size(Pos2::new(x1 - lock_w, field_y), Vec2::new(lock_w, field_h));

        let w_resp = self.dimension_field(ui, p, w_rect, SizeField::Width);
        if w_resp.changed() {
            self.apply_width_edit(ctx);
        } else if w_resp.lost_focus() && !w_resp.has_focus() {
            self.sync_size_text();
        }

        p.text(
            Pos2::new(w_rect.max.x + sep_w / 2.0, field_y + field_h / 2.0),
            Align2::CENTER_CENTER,
            "×",
            font_regular(13.0),
            MUTED,
        );

        let h_resp = self.dimension_field(ui, p, h_rect, SizeField::Height);
        if h_resp.changed() {
            self.apply_height_edit(ctx);
        } else if h_resp.lost_focus() && !h_resp.has_focus() {
            self.sync_size_text();
        }

        // Aspect-ratio lock toggle.
        let lock_id = ui.scope_id().with("aspect_lock_toggle");
        let lock_resp = ui.interact(lock_rect, lock_id, Sense::click());
        if lock_resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        let (lock_fill, lock_border, lock_fg) =
            choice_colors(self.aspect_locked, lock_resp.hovered());
        p.rect_filled(
            lock_rect,
            CornerRadius::same(pill_radius(lock_rect.height())),
            lock_fill,
        );
        if !self.aspect_locked {
            p.rect_stroke(
                lock_rect,
                CornerRadius::same(pill_radius(lock_rect.height())),
                Stroke::new(1.0, lock_border),
                StrokeKind::Inside,
            );
        }
        icon(
            p,
            if self.aspect_locked {
                Icon::Lock
            } else {
                Icon::Unlock
            },
            Rect::from_center_size(lock_rect.center(), Vec2::splat(16.0)),
            lock_fg,
            1.7,
        );
        let lock_tip = if self.aspect_locked {
            "Aspect ratio locked to the crop — edits scale proportionally. Click for free resize."
        } else {
            "Free resize — width and height change independently. Click to lock aspect."
        };
        Self::mark_focus(&lock_resp, p, lock_rect, 9);
        if lock_resp.on_hover_text(lock_tip).clicked() {
            self.aspect_locked = !self.aspect_locked;
        }

        // Quick output-size presets, matching the launcher resolution choices.
        let preset_y = field_y + field_h + if compact { 6.0 } else { 7.0 };
        let preset_h = if compact { 22.0 } else { 24.0 };
        let preset_gap = 6.0;
        let chip_w = ((inner_w - preset_gap * 2.0) / 3.0).floor();
        let options = [
            ("Native", Resolution::HighRes),
            ("720p", Resolution::P720),
            ("480p", Resolution::P480),
        ];
        let native_active = self.out_w == source_w && self.out_h == source_h;
        let mut clicked_preset: Option<Resolution> = None;
        for (i, (label, preset)) in options.into_iter().enumerate() {
            let chip = Rect::from_min_size(
                Pos2::new(x0 + i as f32 * (chip_w + preset_gap), preset_y),
                Vec2::new(chip_w, preset_h),
            );
            let (tw, th) = preset.target_size(source_w, source_h);
            let active = if preset == Resolution::HighRes {
                native_active
            } else {
                !native_active && self.out_w == tw && self.out_h == th
            };
            let id = ui.scope_id().with(("output_preset", preset.as_str()));
            let resp = ui.interact(chip, id, Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let (fill, border, fg) = choice_colors(active, resp.hovered());
            p.rect_filled(chip, CornerRadius::same(pill_radius(chip.height())), fill);
            if !active {
                p.rect_stroke(
                    chip,
                    CornerRadius::same(pill_radius(chip.height())),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
            let g = p.layout_no_wrap(label.to_owned(), font_semibold(11.0), fg);
            p.galley(
                Pos2::new(
                    chip.center().x - g.size().x / 2.0,
                    chip.center().y - g.size().y / 2.0,
                ),
                g,
                fg,
            );
            Self::mark_focus(&resp, p, chip, 7);
            if resp.on_hover_text(format!("{tw} × {th} px")).clicked() {
                clicked_preset = Some(preset);
            }
        }
        if let Some(preset) = clicked_preset {
            self.apply_preset(ctx, preset);
        }
    }

    fn set_handle_cursor(&self, ctx: &egui::Context, handle: CropHandle) {
        let icon = match handle {
            CropHandle::N | CropHandle::S => CursorIcon::ResizeVertical,
            CropHandle::E | CropHandle::W => CursorIcon::ResizeHorizontal,
            CropHandle::NW | CropHandle::SE => CursorIcon::ResizeNwSe,
            CropHandle::NE | CropHandle::SW => CursorIcon::ResizeNeSw,
        };
        ctx.set_cursor_icon(icon);
    }

    /// Crop aspect-ratio chips (Freehand + popular ratios) and reset button.
    fn draw_crop_toolbar(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        ctx: &egui::Context,
    ) {
        let chip_h = 23.0;
        let chip_font = font_semibold(10.5);
        let label = "CROP";
        let label_w = p
            .layout_no_wrap(label.to_owned(), font_mono(8.5), MUTED)
            .size()
            .x;
        let head_w = 7.0 + 13.0 + 6.0 + label_w + 9.0;
        let reset_w = 52.0;
        let reset_rect = Rect::from_min_size(
            Pos2::new(rect.max.x - reset_w, rect.center().y - chip_h / 2.0),
            Vec2::new(reset_w, chip_h),
        );
        let chips_start = rect.min.x + head_w;
        let avail = (reset_rect.min.x - 8.0 - chips_start).max(40.0);

        let labels: Vec<&'static str> = CropAspect::ALL.iter().map(|a| a.label()).collect();
        let text_widths: Vec<f32> = labels
            .iter()
            .map(|label| {
                p.layout_no_wrap((*label).to_owned(), chip_font.clone(), TEXT)
                    .size()
                    .x
            })
            .collect();
        let mut pad_x = 7.0_f32;
        let mut gap = 4.0_f32;
        let mut widths: Vec<f32> = Vec::new();
        for _ in 0..16 {
            widths = text_widths.iter().map(|w| w + pad_x * 2.0).collect();
            let total: f32 =
                widths.iter().sum::<f32>() + gap * (CropAspect::ALL.len().saturating_sub(1)) as f32;
            if total <= avail || (pad_x <= 4.0 && gap <= 2.0) {
                break;
            }
            pad_x = (pad_x - 0.35).max(4.0);
            gap = (gap - 0.2).max(2.0);
        }

        icon(
            p,
            Icon::Crop,
            Rect::from_center_size(
                Pos2::new(rect.min.x + 13.5, rect.center().y),
                Vec2::splat(13.0),
            ),
            MUTED,
            1.5,
        );
        p.text(
            Pos2::new(rect.min.x + 26.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font_mono(8.5),
            MUTED,
        );

        let mut clicked_aspect: Option<CropAspect> = None;
        let mut x = chips_start;
        for (lock, width) in CropAspect::ALL.into_iter().zip(widths) {
            let chip = Rect::from_min_size(
                Pos2::new(x, rect.center().y - chip_h / 2.0),
                Vec2::new(width, chip_h),
            );
            let id = ui.scope_id().with(("preview_crop_aspect", lock.label()));
            let resp = ui.interact(chip, id, Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let selected = self.crop_aspect == lock;
            let (fill, border, fg) = choice_colors(selected, resp.hovered());
            p.rect_filled(chip, CornerRadius::same(pill_radius(chip_h)), fill);
            if !selected {
                p.rect_stroke(
                    chip,
                    CornerRadius::same(pill_radius(chip_h)),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
            let g = p.layout_no_wrap(lock.label().to_owned(), chip_font.clone(), fg);
            p.galley(
                Pos2::new(
                    chip.center().x - g.size().x / 2.0,
                    chip.center().y - g.size().y / 2.0,
                ),
                g,
                fg,
            );
            let tip = match lock {
                CropAspect::Free => "Freehand crop — drag any width and height".to_owned(),
                _ => format!("Lock the crop to {}", lock.label()),
            };
            Self::mark_focus(&resp, p, chip, 7);
            if resp.on_hover_text(tip).clicked() {
                clicked_aspect = Some(lock);
            }
            x += width + gap;
        }

        let (mw, mh) = self.master_size();
        let crop_is_full = self.crop.is_full(mw, mh);
        let reset_id = ui.scope_id().with("preview_crop_reset");
        let reset_resp = ui.interact(reset_rect, reset_id, Sense::click());
        if reset_resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        let (rfill, rborder, rfg) = if reset_resp.hovered() && !crop_is_full {
            (BG3, alpha(ACCENT, 130), TEXT)
        } else {
            (BG3, BORDER_SOFT, if crop_is_full { FAINT } else { MUTED })
        };
        p.rect_filled(reset_rect, CornerRadius::same(pill_radius(chip_h)), rfill);
        p.rect_stroke(
            reset_rect,
            CornerRadius::same(pill_radius(chip_h)),
            Stroke::new(1.0, rborder),
            StrokeKind::Inside,
        );
        let rg = p.layout_no_wrap("Reset".to_owned(), chip_font.clone(), rfg);
        p.galley(
            Pos2::new(
                reset_rect.center().x - rg.size().x / 2.0,
                reset_rect.center().y - rg.size().y / 2.0,
            ),
            rg,
            rfg,
        );
        Self::mark_focus(&reset_resp, p, reset_rect, 7);
        let reset_clicked = reset_resp
            .on_hover_text("Reset the crop to the full frame")
            .clicked();

        if clicked_aspect.is_some() || reset_clicked {
            self.set_canvas_tool(ctx, CanvasTool::Crop);
        }
        if let Some(lock) = clicked_aspect {
            if self.crop_aspect != lock {
                self.crop_aspect = lock;
                if let Some(ratio) = lock.ratio() {
                    let base = (self.out_w, self.out_h);
                    let new_crop = crop::fit_crop_to_ratio(self.crop, ratio, mw, mh);
                    self.set_crop(ctx, new_crop, base, true);
                } else {
                    ctx.request_repaint();
                }
            }
        }
        if reset_clicked {
            let base = (self.out_w, self.out_h);
            self.set_crop(ctx, CropRect::full(mw, mh), base, true);
        }
    }

    /// Mouse handling for the crop overlay: drag handles to resize, drag inside
    /// the selection to move which pixels are kept, or drag outside it (or on a
    /// full-frame crop) to draw a fresh freehand / ratio-locked crop.
    fn handle_crop_canvas(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        canvas_rect: Rect,
        fit_rect: Rect,
    ) {
        let (mw, mh) = self.master_size();
        if mw == 0 || mh == 0 {
            return;
        }
        let resp = ui.interact(
            canvas_rect,
            ui.scope_id().with("crop_canvas"),
            Sense::click_and_drag(),
        );
        let pointer_pos = ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()));
        let press_origin = ctx.input(|i| i.pointer.press_origin());
        let primary_down = ctx.input(|i| i.pointer.primary_down());
        let shift = ctx.input(|i| i.modifiers.shift);
        let crop_r = crop::crop_screen_rect(fit_rect, mw, mh, self.crop);
        let full = self.crop.is_full(mw, mh);

        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(origin) = press_origin {
                let origin = Pos2::new(
                    origin.x.clamp(canvas_rect.min.x, canvas_rect.max.x),
                    origin.y.clamp(canvas_rect.min.y, canvas_rect.max.y),
                );
                if let Some(handle) = crop::hit_handle(origin, fit_rect, mw, mh, self.crop, 15.0) {
                    self.crop_drag = Some(CropDrag::Resize {
                        handle,
                        start_crop: self.crop,
                        base_out: (self.out_w, self.out_h),
                    });
                } else if !full && crop_r.contains(origin) {
                    let start_pointer = crop::view_to_master(fit_rect, mw, mh, origin);
                    self.crop_drag = Some(CropDrag::Move {
                        start_crop: self.crop,
                        start_pointer,
                        base_out: (self.out_w, self.out_h),
                    });
                } else if fit_rect.contains(origin) {
                    let anchor = crop::view_to_master(fit_rect, mw, mh, origin);
                    self.crop_drag = Some(CropDrag::New {
                        anchor,
                        base_out: (self.out_w, self.out_h),
                    });
                }
            }
        }

        if let Some(drag) = self.crop_drag {
            if resp.dragged_by(egui::PointerButton::Primary) {
                if let Some(ptr) = pointer_pos {
                    let cur = crop::view_to_master(fit_rect, mw, mh, ptr);
                    let (new_crop, base_out) = match drag {
                        CropDrag::New { anchor, base_out } => {
                            let crop_rect = if shift {
                                crop::new_crop_ratio(anchor, cur, 1.0, mw, mh, crop::MIN_CROP)
                            } else if let Some(ratio) = self.crop_aspect.ratio() {
                                crop::new_crop_ratio(anchor, cur, ratio, mw, mh, crop::MIN_CROP)
                            } else {
                                crop::new_crop_free(anchor, cur, mw, mh, crop::MIN_CROP)
                            };
                            (crop_rect, base_out)
                        }
                        CropDrag::Move {
                            start_crop,
                            start_pointer,
                            base_out,
                        } => (
                            crop::move_crop(start_crop, start_pointer, cur, mw, mh),
                            base_out,
                        ),
                        CropDrag::Resize {
                            handle,
                            start_crop,
                            base_out,
                        } => {
                            let crop_rect = if shift {
                                crop::resize_crop_ratio(
                                    start_crop,
                                    handle,
                                    cur,
                                    1.0,
                                    mw,
                                    mh,
                                    crop::MIN_CROP,
                                )
                            } else if let Some(ratio) = self.crop_aspect.ratio() {
                                crop::resize_crop_ratio(
                                    start_crop,
                                    handle,
                                    cur,
                                    ratio,
                                    mw,
                                    mh,
                                    crop::MIN_CROP,
                                )
                            } else {
                                crop::resize_crop_free(
                                    start_crop,
                                    handle,
                                    cur,
                                    mw,
                                    mh,
                                    crop::MIN_CROP,
                                )
                            };
                            (crop_rect, base_out)
                        }
                    };
                    self.set_crop(ctx, new_crop, base_out, false);
                }
            }
        }

        // Finish the drag (also catches a release outside the window).
        if self.crop_drag.is_some()
            && (resp.drag_stopped_by(egui::PointerButton::Primary) || !primary_down)
        {
            self.crop_drag = None;
            self.ensure_output();
            ctx.request_repaint();
        }

        // Cursor feedback.
        if let Some(drag) = self.crop_drag {
            match drag {
                CropDrag::New { .. } => ctx.set_cursor_icon(CursorIcon::Crosshair),
                CropDrag::Move { .. } => ctx.set_cursor_icon(CursorIcon::Grabbing),
                CropDrag::Resize { handle, .. } => self.set_handle_cursor(ctx, handle),
            }
        } else if resp.contains_pointer() {
            if let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) {
                let current_crop_r = crop::crop_screen_rect(fit_rect, mw, mh, self.crop);
                if let Some(handle) = crop::hit_handle(ptr, fit_rect, mw, mh, self.crop, 15.0) {
                    self.set_handle_cursor(ctx, handle);
                } else if !self.crop.is_full(mw, mh) && current_crop_r.contains(ptr) {
                    ctx.set_cursor_icon(CursorIcon::Grab);
                } else if fit_rect.contains(ptr) {
                    ctx.set_cursor_icon(CursorIcon::Crosshair);
                }
            }
        }
    }

    fn draw_crop_overlay(
        &self,
        p: &egui::Painter,
        canvas_rect: Rect,
        fit_rect: Rect,
        show_handles: bool,
    ) {
        let (mw, mh) = self.master_size();
        if mw == 0 || mh == 0 {
            return;
        }
        let crop_r = crop::crop_screen_rect(fit_rect, mw, mh, self.crop);
        let full = self.crop.is_full(mw, mh);

        if !full {
            let dim = Color32::from_rgba_unmultiplied(4, 7, 12, 150);
            let clip = p.with_clip_rect(canvas_rect.intersect(fit_rect));
            clip.rect_filled(
                Rect::from_min_max(fit_rect.min, Pos2::new(fit_rect.max.x, crop_r.min.y)),
                CornerRadius::ZERO,
                dim,
            );
            clip.rect_filled(
                Rect::from_min_max(Pos2::new(fit_rect.min.x, crop_r.max.y), fit_rect.max),
                CornerRadius::ZERO,
                dim,
            );
            clip.rect_filled(
                Rect::from_min_max(
                    Pos2::new(fit_rect.min.x, crop_r.min.y),
                    Pos2::new(crop_r.min.x, crop_r.max.y),
                ),
                CornerRadius::ZERO,
                dim,
            );
            clip.rect_filled(
                Rect::from_min_max(
                    Pos2::new(crop_r.max.x, crop_r.min.y),
                    Pos2::new(fit_rect.max.x, crop_r.max.y),
                ),
                CornerRadius::ZERO,
                dim,
            );
        }

        // Rule-of-thirds guides
        if crop_r.width() > 54.0 && crop_r.height() > 54.0 {
            let guide = Color32::from_rgba_unmultiplied(255, 255, 255, if full { 30 } else { 52 });
            for i in 1..=2 {
                let t = i as f32 / 3.0;
                let gx = crop_r.min.x + crop_r.width() * t;
                let gy = crop_r.min.y + crop_r.height() * t;
                p.line_segment(
                    [Pos2::new(gx, crop_r.min.y), Pos2::new(gx, crop_r.max.y)],
                    Stroke::new(1.0, guide),
                );
                p.line_segment(
                    [Pos2::new(crop_r.min.x, gy), Pos2::new(crop_r.max.x, gy)],
                    Stroke::new(1.0, guide),
                );
            }
        }

        // Crop border
        p.rect_stroke(
            crop_r.expand(1.0),
            CornerRadius::same(2),
            Stroke::new(2.5, Color32::from_rgba_unmultiplied(4, 7, 12, 120)),
            StrokeKind::Outside,
        );
        p.rect_stroke(
            crop_r,
            CornerRadius::same(1),
            Stroke::new(1.6, alpha(ACCENT, if full { 180 } else { 255 })),
            StrokeKind::Inside,
        );

        if !show_handles {
            return;
        }

        // Eight drag handles
        let active_handle = match self.crop_drag {
            Some(CropDrag::Resize { handle, .. }) => Some(handle),
            _ => None,
        };
        for (handle, pos) in crop::handle_points(fit_rect, mw, mh, self.crop) {
            let active = active_handle == Some(handle);
            if handle.is_corner() {
                let outer = Rect::from_center_size(pos, Vec2::splat(13.0));
                p.rect_filled(
                    outer,
                    CornerRadius::same(4),
                    Color32::from_rgba_unmultiplied(4, 7, 12, 225),
                );
                let inner = Rect::from_center_size(pos, Vec2::splat(9.0));
                p.rect_filled(
                    inner,
                    CornerRadius::same(2),
                    if active {
                        ACCENT_HOT
                    } else {
                        Color32::from_rgb(250, 252, 255)
                    },
                );
            } else {
                let horizontal = matches!(handle, CropHandle::N | CropHandle::S);
                let size = if horizontal {
                    Vec2::new(18.0, 7.0)
                } else {
                    Vec2::new(7.0, 18.0)
                };
                let outer = Rect::from_center_size(pos, size + Vec2::splat(2.0));
                p.rect_filled(
                    outer,
                    CornerRadius::same(4),
                    Color32::from_rgba_unmultiplied(4, 7, 12, 225),
                );
                let inner = Rect::from_center_size(pos, size);
                p.rect_filled(
                    inner,
                    CornerRadius::same(3),
                    if active {
                        ACCENT_HOT
                    } else {
                        Color32::from_rgb(250, 252, 255)
                    },
                );
            }
        }
    }

    fn paint_text_chip(
        &self,
        ui: &mut Ui,
        p: &egui::Painter,
        ctx: &egui::Context,
        rect: Rect,
        id_salt: &'static str,
        label: &str,
        enabled: bool,
        tip: &str,
    ) -> bool {
        let resp = ui.interact(rect, ui.scope_id().with(id_salt), Sense::click());
        if enabled && resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        let (fill, border, fg) = if !enabled {
            (BG3, BORDER_SOFT, FAINT)
        } else if resp.hovered() {
            (BG3, alpha(ACCENT, 130), TEXT)
        } else {
            (BG3, BORDER_SOFT, MUTED)
        };
        p.rect_filled(rect, CornerRadius::same(7), fill);
        p.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        let g = p.layout_no_wrap(label.to_owned(), font_semibold(10.5), fg);
        p.galley(
            Pos2::new(
                rect.center().x - g.size().x / 2.0,
                rect.center().y - g.size().y / 2.0,
            ),
            g,
            fg,
        );
        Self::mark_focus(&resp, p, rect, 7);
        enabled && resp.on_hover_text(tip).clicked()
    }

    fn handle_mark_canvas(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        canvas_rect: Rect,
        fit_rect: Rect,
    ) {
        let (mw, mh) = self.master_size();
        if mw == 0 || mh == 0 {
            return;
        }
        let resp = ui.interact(
            canvas_rect,
            ui.scope_id().with("mark_canvas"),
            Sense::click_and_drag(),
        );
        let pointer_pos = ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()));
        let press_origin = ctx.input(|i| i.pointer.press_origin());
        let primary_down = ctx.input(|i| i.pointer.primary_down());
        let shift = ctx.input(|i| i.modifiers.shift);
        let crop_r = crop::crop_screen_rect(fit_rect, mw, mh, self.crop);
        let scale = (fit_rect.width() / mw.max(1) as f32).max(0.001);
        let slop = (10.0 / scale).max(4.0);
        let handle_radius = 12.0;
        let (min_x, min_y, max_x, max_y) = crop_limits(self.crop);

        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(origin) = press_origin {
                let master = crop::view_to_master(fit_rect, mw, mh, origin);
                let point = clamp_to_crop(master, self.crop);
                let mut started_edit = false;
                if let Some(index) = self.selected_mark.filter(|&index| index < self.marks.len()) {
                    let bounds = mark_view_rect(&self.marks[index], fit_rect, mw, mh);
                    if let Some(handle) = hit_mark_handle(origin, bounds, handle_radius) {
                        let square = shift
                            || (self.box_square && matches!(self.marks[index], Mark::Box { .. }));
                        self.mark_edit = Some(MarkEdit::Resize {
                            index,
                            handle,
                            start: self.marks[index].clone(),
                            square,
                        });
                        started_edit = true;
                    }
                }
                if !started_edit && crop_r.contains(origin) {
                    if let Some(index) = annotate::hit_mark(&self.marks, point.0, point.1, slop) {
                        self.select_mark(index);
                        self.mark_edit = Some(MarkEdit::Move {
                            index,
                            start: self.marks[index].clone(),
                            start_pointer: point,
                        });
                    } else {
                        self.selected_mark = None;
                        let style = self.mark_style.clamped();
                        self.mark_draft = Some(match self.canvas_tool {
                            CanvasTool::Circle if self.circle_ellipse || shift => {
                                MarkDraft::Ellipse {
                                    anchor: point,
                                    current: point,
                                    circle: shift,
                                    style,
                                }
                            }
                            CanvasTool::Circle => MarkDraft::Freehand {
                                points: vec![point],
                                style,
                            },
                            CanvasTool::Box => MarkDraft::Box {
                                anchor: point,
                                current: point,
                                square: self.box_square || shift,
                                style,
                            },
                            CanvasTool::Crop | CanvasTool::Text => unreachable!(),
                        });
                    }
                }
            }
        }

        if let Some(edit) = self.mark_edit.clone() {
            if resp.dragged_by(egui::PointerButton::Primary) || primary_down {
                if let Some(ptr) = pointer_pos {
                    let master = crop::view_to_master(fit_rect, mw, mh, ptr);
                    let point = clamp_to_crop(master, self.crop);
                    match edit {
                        MarkEdit::Move {
                            index,
                            start,
                            start_pointer,
                        } => {
                            if let Some(mark) = self.marks.get_mut(index) {
                                *mark = start;
                                mark.translate(
                                    point.0 - start_pointer.0,
                                    point.1 - start_pointer.1,
                                    min_x,
                                    min_y,
                                    max_x,
                                    max_y,
                                );
                            }
                        }
                        MarkEdit::Resize {
                            index,
                            handle,
                            start,
                            square,
                        } => {
                            if let Some(mark) = self.marks.get_mut(index) {
                                let next = annotate::resize_bounds(
                                    start.bounds(),
                                    handle,
                                    point,
                                    min_x,
                                    min_y,
                                    max_x,
                                    max_y,
                                    MIN_MARK_SIZE,
                                    square || shift,
                                );
                                *mark = start;
                                mark.set_bounds(next);
                            }
                        }
                    }
                    ctx.request_repaint();
                }
            }
        }

        if let Some(draft) = self.mark_draft.as_mut() {
            if resp.dragged_by(egui::PointerButton::Primary) || primary_down {
                if let Some(ptr) = pointer_pos {
                    let master = crop::view_to_master(fit_rect, mw, mh, ptr);
                    let point = clamp_to_crop(master, self.crop);
                    if shift {
                        if let MarkDraft::Freehand { points, style } = draft {
                            let anchor = points.first().copied().unwrap_or(point);
                            *draft = MarkDraft::Ellipse {
                                anchor,
                                current: point,
                                circle: true,
                                style: *style,
                            };
                        }
                    }
                    match draft {
                        MarkDraft::Freehand { points, .. } => {
                            annotate::push_freehand_point(points, point, 0.75);
                        }
                        MarkDraft::Box {
                            current, square, ..
                        } => {
                            *current = point;
                            *square = self.box_square || shift;
                        }
                        MarkDraft::Ellipse {
                            current, circle, ..
                        } => {
                            *current = point;
                            *circle = shift;
                        }
                    }
                    ctx.request_repaint();
                }
            }
        }

        let released = resp.drag_stopped_by(egui::PointerButton::Primary) || !primary_down;
        if self.mark_edit.is_some() && released {
            self.mark_edit = None;
            self.marks_changed(ctx);
        }
        if self.mark_draft.is_some() && released {
            if let Some(draft) = self.mark_draft.take() {
                if let Some(mark) = draft.to_mark() {
                    self.marks.push(mark);
                    self.select_mark(self.marks.len() - 1);
                    self.marks_changed(ctx);
                } else {
                    ctx.request_repaint();
                }
            }
        }

        if resp.clicked_by(egui::PointerButton::Primary) && self.mark_edit.is_none() {
            if let Some(origin) = press_origin.or(pointer_pos) {
                if crop_r.contains(origin) {
                    let master = crop::view_to_master(fit_rect, mw, mh, origin);
                    let point = clamp_to_crop(master, self.crop);
                    if let Some(index) = annotate::hit_mark(&self.marks, point.0, point.1, slop) {
                        self.select_mark(index);
                        ctx.request_repaint();
                    } else if self.selected_mark.take().is_some() {
                        ctx.request_repaint();
                    }
                }
            }
        }

        if let Some(edit) = &self.mark_edit {
            match edit {
                MarkEdit::Move { .. } => ctx.set_cursor_icon(CursorIcon::Grabbing),
                MarkEdit::Resize { handle, .. } => self.set_handle_cursor(ctx, *handle),
            }
        } else if self.mark_draft.is_some() {
            ctx.set_cursor_icon(CursorIcon::Crosshair);
        } else if resp.contains_pointer() {
            if let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) {
                let mut cursor = None;
                if let Some(index) = self.selected_mark.filter(|&index| index < self.marks.len()) {
                    let bounds = mark_view_rect(&self.marks[index], fit_rect, mw, mh);
                    if let Some(handle) = hit_mark_handle(ptr, bounds, handle_radius) {
                        cursor = Some(handle);
                    }
                }
                if let Some(handle) = cursor {
                    self.set_handle_cursor(ctx, handle);
                } else if crop_r.contains(ptr) {
                    let master = crop::view_to_master(fit_rect, mw, mh, ptr);
                    let point = clamp_to_crop(master, self.crop);
                    if annotate::hit_mark(&self.marks, point.0, point.1, slop).is_some() {
                        ctx.set_cursor_icon(CursorIcon::Grab);
                    } else {
                        ctx.set_cursor_icon(CursorIcon::Crosshair);
                    }
                }
            }
        }
    }

    fn draw_marks_overlay(&self, p: &egui::Painter, canvas_rect: Rect, fit_rect: Rect) {
        let (mw, mh) = self.master_size();
        if mw == 0 || mh == 0 {
            return;
        }
        let crop_r = crop::crop_screen_rect(fit_rect, mw, mh, self.crop);
        let clip = p.with_clip_rect(canvas_rect.intersect(crop_r));
        let scale = fit_rect.width() / mw.max(1) as f32;
        for mark in &self.marks {
            paint_mark_overlay(&clip, mark, fit_rect, mw, mh, scale);
        }
        if let Some(draft) = &self.mark_draft {
            if let Some(mark) = draft_preview_mark(draft) {
                paint_mark_overlay(&clip, &mark, fit_rect, mw, mh, scale);
            }
        }
        if !self.canvas_tool.is_highlight() {
            return;
        }
        let Some(index) = self.selected_mark.filter(|&index| index < self.marks.len()) else {
            return;
        };
        let bounds = mark_view_rect(&self.marks[index], fit_rect, mw, mh);
        let select = p.with_clip_rect(canvas_rect);
        select.rect_stroke(
            bounds.expand(3.0),
            CornerRadius::same(2),
            Stroke::new(1.2, alpha(ACCENT, 210)),
            StrokeKind::Outside,
        );
        let active_handle = match &self.mark_edit {
            Some(MarkEdit::Resize { handle, .. }) => Some(*handle),
            _ => None,
        };
        for (handle, pos) in mark_handle_points(bounds) {
            let active = active_handle == Some(handle);
            if handle.is_corner() {
                let outer = Rect::from_center_size(pos, Vec2::splat(11.0));
                select.rect_filled(
                    outer,
                    CornerRadius::same(3),
                    Color32::from_rgba_unmultiplied(4, 7, 12, 225),
                );
                let inner = Rect::from_center_size(pos, Vec2::splat(7.0));
                select.rect_filled(
                    inner,
                    CornerRadius::same(2),
                    if active {
                        ACCENT_HOT
                    } else {
                        Color32::from_rgb(250, 252, 255)
                    },
                );
            } else {
                let horizontal = matches!(handle, CropHandle::N | CropHandle::S);
                let size = if horizontal {
                    Vec2::new(16.0, 6.0)
                } else {
                    Vec2::new(6.0, 16.0)
                };
                let outer = Rect::from_center_size(pos, size + Vec2::splat(2.0));
                select.rect_filled(
                    outer,
                    CornerRadius::same(3),
                    Color32::from_rgba_unmultiplied(4, 7, 12, 225),
                );
                let inner = Rect::from_center_size(pos, size);
                select.rect_filled(
                    inner,
                    CornerRadius::same(2),
                    if active {
                        ACCENT_HOT
                    } else {
                        Color32::from_rgb(250, 252, 255)
                    },
                );
            }
        }
    }

    fn draw_text_panel(&mut self, ui: &mut Ui, p: &egui::Painter, rect: Rect, ctx: &egui::Context) {
        p.rect_filled(rect, CornerRadius::same(12), BG2);
        p.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );
        let x0 = rect.min.x + 12.0;
        let x1 = rect.max.x - 12.0;
        let y0 = rect.min.y + 10.0;

        let label = "TEXT";
        let label_galley = p.layout_no_wrap(label.to_owned(), font_mono(8.5), MUTED);
        p.galley(
            Pos2::new(x0, y0 + 11.0 - label_galley.size().y / 2.0),
            label_galley,
            MUTED,
        );

        let undo_w = 46.0;
        let delete_w = 52.0;
        let delete_rect =
            Rect::from_min_size(Pos2::new(x1 - delete_w, y0), Vec2::new(delete_w, 22.0));
        let undo_rect = Rect::from_min_size(
            Pos2::new(delete_rect.min.x - 6.0 - undo_w, y0),
            Vec2::new(undo_w, 22.0),
        );
        if self.paint_text_chip(
            ui,
            p,
            ctx,
            undo_rect,
            "text_panel_undo",
            "Undo",
            !self.labels.is_empty(),
            "Undo the last text caption",
        ) {
            self.undo_label(ctx);
        }
        if self.paint_text_chip(
            ui,
            p,
            ctx,
            delete_rect,
            "text_panel_delete",
            "Delete",
            self.selected_label.is_some(),
            "Delete the selected caption",
        ) {
            self.delete_selected_label(ctx);
        }

        let chip_y = y0 + 28.0;
        let chip_gap = 4.0;
        let chip_w = ((x1 - x0) - chip_gap * 2.0) / 3.0;
        let place_rect = Rect::from_min_size(Pos2::new(x0, chip_y), Vec2::new(chip_w, 22.0));
        let add_rect = Rect::from_min_size(
            Pos2::new(x0 + chip_w + chip_gap, chip_y),
            Vec2::new(chip_w, 22.0),
        );
        let plate_rect = Rect::from_min_size(
            Pos2::new(x0 + (chip_w + chip_gap) * 2.0, chip_y),
            Vec2::new(chip_w, 22.0),
        );
        if self.paint_choice_chip(
            ui,
            p,
            ctx,
            place_rect,
            "text_panel_place",
            "Place",
            self.canvas_tool.is_text(),
            "Click the styled image to add text on the screenshot or padding",
        ) {
            self.set_canvas_tool(ctx, CanvasTool::Text);
        }
        if self.paint_text_chip(
            ui,
            p,
            ctx,
            add_rect,
            "text_panel_add",
            "Add",
            true,
            "Add a caption in the centre of the styled image",
        ) {
            self.set_canvas_tool(ctx, CanvasTool::Text);
            self.ensure_output();
            let (cw, ch) = self.canvas_size();
            let (w, h) = label::measure(
                if self.label_draft.trim().is_empty() {
                    "Text"
                } else {
                    self.label_draft.as_str()
                },
                self.label_style,
            );
            self.add_label_at(ctx, (cw as f32 - w) * 0.5, (ch as f32 - h) * 0.5);
        }
        let plate_on = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style.plate)
            .unwrap_or(self.label_style.plate);
        if self.paint_choice_chip(
            ui,
            p,
            ctx,
            plate_rect,
            "text_panel_plate",
            "Plate",
            plate_on,
            "Draw a rounded plate behind the selected caption",
        ) {
            let mut style = self
                .selected_label
                .and_then(|index| self.labels.get(index))
                .map(|label| label.style)
                .unwrap_or(self.label_style);
            style.plate = !style.plate;
            self.apply_label_style(ctx, style);
        }

        let field_rect = Rect::from_min_size(Pos2::new(x0, y0 + 56.0), Vec2::new(x1 - x0, 50.0));
        p.rect_filled(field_rect, CornerRadius::same(8), BG0);
        let field_frame = egui::Frame::NONE.inner_margin(Margin::symmetric(8, 6));
        let te = egui::TextEdit::multiline(&mut self.label_draft)
            .id_salt("preview_label_text")
            .frame(field_frame)
            .font(font_regular(12.5))
            .text_color(TEXT)
            .desired_width(field_rect.width() - 16.0)
            .desired_rows(2)
            .hint_text(egui::RichText::new("Caption text").color(MUTED));
        let field_resp = ui.put(field_rect, te);
        let field_border = if field_resp.has_focus() {
            ACCENT
        } else if field_resp.hovered() {
            alpha(ACCENT, 150)
        } else {
            BORDER
        };
        p.rect_stroke(
            field_rect,
            CornerRadius::same(8),
            Stroke::new(1.0, field_border),
            StrokeKind::Inside,
        );
        if field_resp.changed() {
            self.apply_label_draft(ctx);
        }

        let slider_y = y0 + 112.0;
        let slider_w = ((x1 - x0) - 10.0) / 2.0;
        let mut size = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style.size)
            .unwrap_or(self.label_style.size);
        let mut opacity = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style.opacity)
            .unwrap_or(self.label_style.opacity);
        Self::decor_slider(
            ui,
            p,
            Rect::from_min_size(Pos2::new(x0, slider_y), Vec2::new(slider_w, 36.0)),
            ctx,
            "text_size",
            "SIZE",
            &mut size,
            LABEL_MAX_SIZE,
            "px",
            "Type size for the selected caption",
            &mut self.sliders,
        );
        Self::decor_slider(
            ui,
            p,
            Rect::from_min_size(
                Pos2::new(x0 + slider_w + 10.0, slider_y),
                Vec2::new(slider_w, 36.0),
            ),
            ctx,
            "text_opacity",
            "OPACITY",
            &mut opacity,
            LABEL_MAX_OPACITY,
            "%",
            "Opacity for the selected caption",
            &mut self.sliders,
        );
        size = size.clamp(LABEL_MIN_SIZE, LABEL_MAX_SIZE);
        opacity = opacity.clamp(LABEL_MIN_OPACITY, LABEL_MAX_OPACITY);
        let current_style = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style)
            .unwrap_or(self.label_style);
        if size != current_style.size || opacity != current_style.opacity {
            let mut style = current_style;
            style.size = size;
            style.opacity = opacity;
            self.apply_label_style(ctx, style);
        }
        let current_style = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style)
            .unwrap_or(self.label_style);

        let swatch_y = y0 + 154.0;
        let swatch_gap = 5.0;
        let swatch = ((x1 - x0) - swatch_gap * (LABEL_COLORS.len() as f32 - 1.0))
            / LABEL_COLORS.len() as f32;
        let shown_color = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style.color)
            .unwrap_or(self.label_style.color);
        for (i, preset) in LABEL_COLORS.iter().enumerate() {
            let chip = Rect::from_min_size(
                Pos2::new(x0 + i as f32 * (swatch + swatch_gap), swatch_y),
                Vec2::new(swatch, 18.0),
            );
            let id = ui.scope_id().with(("text_color", preset.name));
            let resp = ui.interact(chip, id, Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            Self::paint_swatch(
                p,
                chip,
                preset.color,
                shown_color == preset.color,
                resp.hovered(),
            );
            Self::mark_focus(&resp, p, chip, 5);
            if resp
                .on_hover_text(format!("{} · recolour the caption", preset.name))
                .clicked()
            {
                let mut style = current_style;
                style.color = preset.color;
                self.apply_label_style(ctx, style);
            }
        }

        let weight_y = y0 + 180.0;
        let weight_gap = 4.0;
        let weight_w = ((x1 - x0) - weight_gap * 3.0) / 4.0;
        let shown_weight = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style.weight)
            .unwrap_or(self.label_style.weight);
        for (i, weight) in LabelWeight::ALL.into_iter().enumerate() {
            let chip = Rect::from_min_size(
                Pos2::new(x0 + i as f32 * (weight_w + weight_gap), weight_y),
                Vec2::new(weight_w, 22.0),
            );
            if self.paint_choice_chip(
                ui,
                p,
                ctx,
                chip,
                weight.label(),
                weight.label(),
                shown_weight == weight,
                "Weight for the selected caption",
            ) {
                let mut style = current_style;
                style.weight = weight;
                self.apply_label_style(ctx, style);
            }
        }

        let font_y = y0 + 208.0;
        let font_gap = 4.0;
        let font_w = ((x1 - x0) - font_gap * 2.0) / 3.0;
        let shown_font = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style.font)
            .unwrap_or(self.label_style.font);
        for (i, font) in LabelFont::ALL.into_iter().enumerate() {
            let chip = Rect::from_min_size(
                Pos2::new(x0 + i as f32 * (font_w + font_gap), font_y),
                Vec2::new(font_w, 22.0),
            );
            if self.paint_choice_chip(
                ui,
                p,
                ctx,
                chip,
                font.label(),
                font.label(),
                shown_font == font,
                "Typeface for the selected caption",
            ) {
                let mut style = current_style;
                style.font = font;
                self.apply_label_style(ctx, style);
            }
        }

        let current_style = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style)
            .unwrap_or(self.label_style);
        let plate_swatch_y = y0 + 236.0;
        let plate_swatch_gap = 4.0;
        let plate_swatch = ((x1 - x0) - plate_swatch_gap * (PLATE_COLORS.len() as f32 - 1.0))
            / PLATE_COLORS.len() as f32;
        let shown_plate = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style.plate_color)
            .unwrap_or(self.label_style.plate_color);
        for (i, preset) in PLATE_COLORS.iter().enumerate() {
            let chip = Rect::from_min_size(
                Pos2::new(
                    x0 + i as f32 * (plate_swatch + plate_swatch_gap),
                    plate_swatch_y,
                ),
                Vec2::new(plate_swatch, 18.0),
            );
            let id = ui.scope_id().with(("text_plate_color", preset.name));
            let resp = ui.interact(chip, id, Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            Self::paint_swatch(
                p,
                chip,
                preset.color,
                shown_plate == preset.color,
                resp.hovered(),
            );
            Self::mark_focus(&resp, p, chip, 5);
            if resp
                .on_hover_text(format!("{} · recolour the caption plate", preset.name))
                .clicked()
            {
                let mut style = current_style;
                style.plate_color = preset.color;
                self.apply_label_style(ctx, style);
            }
        }

        let mut plate_opacity = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style.plate_opacity)
            .unwrap_or(self.label_style.plate_opacity);
        Self::decor_slider(
            ui,
            p,
            Rect::from_min_size(Pos2::new(x0, y0 + 260.0), Vec2::new(x1 - x0, 36.0)),
            ctx,
            "text_plate_opacity",
            "PLATE",
            &mut plate_opacity,
            LABEL_MAX_PLATE_OPACITY,
            "%",
            "Plate opacity for the selected caption. Zero leaves the plate transparent",
            &mut self.sliders,
        );
        plate_opacity = plate_opacity.clamp(LABEL_MIN_PLATE_OPACITY, LABEL_MAX_PLATE_OPACITY);
        let current_style = self
            .selected_label
            .and_then(|index| self.labels.get(index))
            .map(|label| label.style)
            .unwrap_or(self.label_style);
        if plate_opacity != current_style.plate_opacity {
            let mut style = current_style;
            style.plate_opacity = plate_opacity;
            self.apply_label_style(ctx, style);
        }
    }

    fn paint_choice_chip(
        &self,
        ui: &mut Ui,
        p: &egui::Painter,
        ctx: &egui::Context,
        rect: Rect,
        id_salt: &'static str,
        label: &str,
        selected: bool,
        tip: &str,
    ) -> bool {
        let resp = ui.interact(rect, ui.scope_id().with(id_salt), Sense::click());
        if resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        let (fill, border, fg) = choice_colors(selected, resp.hovered());
        p.rect_filled(rect, CornerRadius::same(pill_radius(rect.height())), fill);
        if !selected {
            p.rect_stroke(
                rect,
                CornerRadius::same(pill_radius(rect.height())),
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
        }
        let g = p.layout_no_wrap(label.to_owned(), font_semibold(10.0), fg);
        p.galley(
            Pos2::new(
                rect.center().x - g.size().x / 2.0,
                rect.center().y - g.size().y / 2.0,
            ),
            g,
            fg,
        );
        Self::mark_focus(&resp, p, rect, 6);
        resp.on_hover_text(tip).clicked()
    }

    fn handle_text_canvas(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        canvas_rect: Rect,
        fit_rect: Rect,
    ) {
        self.ensure_output();
        let (cw, ch) = self.canvas_size();
        let resp = ui.interact(
            canvas_rect,
            ui.scope_id().with("text_canvas"),
            Sense::click_and_drag(),
        );
        let pointer_pos = ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()));
        let press_origin = ctx.input(|i| i.pointer.press_origin());
        let primary_down = ctx.input(|i| i.pointer.primary_down());
        let scale = (fit_rect.width() / cw.max(1) as f32).max(0.001);
        let slop = (8.0 / scale).max(3.0);
        let handle_radius = 12.0;

        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(origin) = press_origin {
                if canvas_rect.contains(origin) {
                    let point = view_to_canvas(fit_rect, cw, ch, origin);
                    let mut started_edit = false;
                    if let Some(index) = self
                        .selected_label
                        .filter(|&index| index < self.labels.len())
                    {
                        let bounds = label_view_rect(&self.labels[index], fit_rect, cw, ch);
                        if let Some(handle) = hit_mark_handle(origin, bounds, handle_radius) {
                            self.label_edit = Some(LabelEdit::Resize {
                                index,
                                handle,
                                start: self.labels[index].clone(),
                            });
                            started_edit = true;
                        }
                    }
                    if !started_edit && fit_rect.contains(origin) {
                        if let Some(index) =
                            label::hit_label(&self.labels, point.0, point.1, cw, ch, slop)
                        {
                            self.select_label(index);
                            let (x, y, _, _) = self.labels[index].bounds(cw, ch);
                            self.label_edit = Some(LabelEdit::Move {
                                index,
                                start_x: x,
                                start_y: y,
                                start_pointer: point,
                            });
                        } else if self.selected_label.take().is_some() {
                            self.sync_label_draft();
                        }
                    }
                }
            }
        }

        if let Some(edit) = self.label_edit.clone() {
            if resp.dragged_by(egui::PointerButton::Primary) || primary_down {
                if let Some(ptr) = pointer_pos {
                    let point = view_to_canvas(fit_rect, cw, ch, ptr);
                    match edit {
                        LabelEdit::Move {
                            index,
                            start_x,
                            start_y,
                            start_pointer,
                        } => {
                            if let Some(label) = self.labels.get_mut(index) {
                                label.set_pixel_origin(start_x, start_y, cw, ch);
                                label.translate(
                                    point.0 - start_pointer.0,
                                    point.1 - start_pointer.1,
                                    cw,
                                    ch,
                                );
                            }
                        }
                        LabelEdit::Resize {
                            index,
                            handle,
                            start,
                        } => {
                            let next = annotate::resize_bounds(
                                start.bounds(cw, ch),
                                handle,
                                point,
                                0.0,
                                0.0,
                                cw as f32,
                                ch as f32,
                                LABEL_MIN_BOX,
                                false,
                            );
                            if let Some(label) = self.labels.get_mut(index) {
                                *label = start;
                                label.set_bounds(next, cw, ch);
                            }
                        }
                    }
                    self.output_dirty = true;
                    self.ensure_output();
                    ctx.request_repaint();
                }
            }
        }

        let released = resp.drag_stopped_by(egui::PointerButton::Primary) || !primary_down;
        if self.label_edit.is_some() && released {
            self.label_edit = None;
            self.labels_changed(ctx);
        }

        if resp.clicked_by(egui::PointerButton::Primary) && self.label_edit.is_none() {
            if let Some(origin) = press_origin.or(pointer_pos) {
                if fit_rect.contains(origin) {
                    let point = view_to_canvas(fit_rect, cw, ch, origin);
                    if let Some(index) =
                        label::hit_label(&self.labels, point.0, point.1, cw, ch, slop)
                    {
                        self.select_label(index);
                        ctx.request_repaint();
                    } else if self.canvas_tool.is_text() {
                        self.add_label_at(ctx, point.0, point.1);
                    } else if self.selected_label.take().is_some() {
                        self.sync_label_draft();
                        ctx.request_repaint();
                    }
                }
            }
        }

        if let Some(LabelEdit::Resize { handle, .. }) = self.label_edit {
            self.set_handle_cursor(ctx, handle);
        } else if self.label_edit.is_some() {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        } else if resp.contains_pointer() {
            if let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) {
                if canvas_rect.contains(ptr) {
                    let mut over_handle = false;
                    if let Some(index) = self
                        .selected_label
                        .filter(|&index| index < self.labels.len())
                    {
                        let bounds = label_view_rect(&self.labels[index], fit_rect, cw, ch);
                        if let Some(handle) = hit_mark_handle(ptr, bounds, handle_radius) {
                            self.set_handle_cursor(ctx, handle);
                            over_handle = true;
                        }
                    }
                    if !over_handle && fit_rect.contains(ptr) {
                        let point = view_to_canvas(fit_rect, cw, ch, ptr);
                        if label::hit_label(&self.labels, point.0, point.1, cw, ch, slop).is_some()
                        {
                            ctx.set_cursor_icon(CursorIcon::Grab);
                        } else if self.canvas_tool.is_text() {
                            ctx.set_cursor_icon(CursorIcon::Text);
                        }
                    }
                }
            }
        }
    }

    fn draw_label_overlay(&self, p: &egui::Painter, canvas_rect: Rect, fit_rect: Rect) {
        let Some(index) = self
            .selected_label
            .filter(|&index| index < self.labels.len())
        else {
            return;
        };
        let (cw, ch) = self.canvas_size();
        let (x0, y0, x1, y1) = self.labels[index].bounds(cw, ch);
        let bounds = Rect::from_min_max(
            canvas_to_view(fit_rect, cw, ch, x0, y0),
            canvas_to_view(fit_rect, cw, ch, x1, y1),
        );
        let select = p.with_clip_rect(canvas_rect);
        select.rect_stroke(
            bounds.expand(3.0),
            CornerRadius::same(3),
            Stroke::new(1.2, alpha(ACCENT, 210)),
            StrokeKind::Outside,
        );
        let active_handle = match &self.label_edit {
            Some(LabelEdit::Resize { handle, .. }) => Some(*handle),
            _ => None,
        };
        for (handle, pos) in mark_handle_points(bounds) {
            let active = active_handle == Some(handle);
            if handle.is_corner() {
                let outer = Rect::from_center_size(pos, Vec2::splat(11.0));
                select.rect_filled(
                    outer,
                    CornerRadius::same(3),
                    Color32::from_rgba_unmultiplied(4, 7, 12, 225),
                );
                let inner = Rect::from_center_size(pos, Vec2::splat(7.0));
                select.rect_filled(
                    inner,
                    CornerRadius::same(2),
                    if active {
                        ACCENT_HOT
                    } else {
                        Color32::from_rgb(250, 252, 255)
                    },
                );
            } else {
                let horizontal = matches!(handle, CropHandle::N | CropHandle::S);
                let size = if horizontal {
                    Vec2::new(16.0, 6.0)
                } else {
                    Vec2::new(6.0, 16.0)
                };
                let outer = Rect::from_center_size(pos, size + Vec2::splat(2.0));
                select.rect_filled(
                    outer,
                    CornerRadius::same(3),
                    Color32::from_rgba_unmultiplied(4, 7, 12, 225),
                );
                let inner = Rect::from_center_size(pos, size);
                select.rect_filled(
                    inner,
                    CornerRadius::same(2),
                    if active {
                        ACCENT_HOT
                    } else {
                        Color32::from_rgb(250, 252, 255)
                    },
                );
            }
        }
    }

    fn draw_ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect().expand(2.0);
        let p = ui.painter_at(rect);
        let mut action: Option<Action> = None;

        // Context menu / paste not needed; keep keyboard shortcuts out of text edits for Ctrl+C only.
        let editing = ctx.text_edit_focused() || self.sliders.is_editing();
        let (ctrl, key_s, key_shift, key_c, key_n, key_z, key_esc, key_h, key_delete) =
            ctx.input(|i| {
                (
                    i.modifiers.ctrl || i.modifiers.command,
                    i.key_pressed(Key::S),
                    i.modifiers.shift,
                    i.key_pressed(Key::C),
                    i.key_pressed(Key::N),
                    i.key_pressed(Key::Z),
                    i.key_pressed(Key::Escape),
                    i.key_pressed(Key::H),
                    i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                )
            });
        if key_esc && self.sliders.is_editing() {
            self.sliders.cancel(&ctx);
        } else if matches!(self.status, Status::ConfirmDiscard) {
            if key_esc {
                self.dismiss_discard(&ctx);
            }
        } else if key_h && !editing && !ctrl {
            self.show_help = !self.show_help;
            ctx.request_repaint();
        } else if ctrl && key_s {
            action = Some(if key_shift {
                Action::SaveAs
            } else {
                Action::Save
            });
        } else if ctrl && key_c && !editing {
            action = Some(Action::Copy);
        } else if ctrl && key_z && !editing && !key_shift {
            self.undo_mark(&ctx);
        } else if key_delete && !editing && !ctrl {
            self.delete_selected_label(&ctx);
        } else if ctrl && key_n {
            action = Some(Action::NewCapture);
        } else if key_esc {
            match escape_action(self.show_help, &self.status, self.kept_capture) {
                EscapeAction::CloseHelp => {
                    self.show_help = false;
                    ctx.request_repaint();
                }
                EscapeAction::DismissPrompt => {
                    self.status = Status::None;
                    ctx.request_repaint();
                }
                EscapeAction::AskDiscard => {
                    self.ask_discard(&ctx, DiscardIntent::Close);
                }
                EscapeAction::ClosePreview => {
                    action = Some(Action::Close);
                }
            }
        }

        p.rect_filled(rect, 0.0, BG1);

        let pad = 24.0;
        let left = rect.min.x + pad;
        let right = rect.max.x - pad;
        let top = rect.min.y + pad;
        let bottom = rect.max.y - pad;
        let width = right - left;

        // ── Header ───────────────────────────────────────────────────────────
        let header_cy = top + 19.0;
        brand_mark(
            &p,
            Rect::from_center_size(Pos2::new(left + 18.0, header_cy), Vec2::splat(36.0)),
            true,
        );
        p.text(
            Pos2::new(left + 48.0, header_cy - 1.0),
            Align2::LEFT_CENTER,
            "RustShot",
            font_bold(20.0),
            TEXT,
        );
        let brand_w = p
            .layout_no_wrap("RustShot".to_owned(), font_bold(20.0), TEXT)
            .size()
            .x;
        let div_x = left + 48.0 + brand_w + 15.0;
        p.line_segment(
            [
                Pos2::new(div_x, header_cy - 9.0),
                Pos2::new(div_x, header_cy + 9.0),
            ],
            Stroke::new(1.0, BORDER),
        );
        p.text(
            Pos2::new(div_x + 15.0, header_cy),
            Align2::LEFT_CENTER,
            "Preview and finish",
            font_regular(13.5),
            MUTED,
        );

        // Right: source mode badge
        badge(
            &p,
            Pos2::new(right, header_cy),
            Align2::RIGHT_CENTER,
            self.source.label(),
            Some(self.source.icon()),
            self.source.accent(),
            alpha(self.source.accent(), 24),
            alpha(self.source.accent(), 115),
        );

        // ── Layout split ─────────────────────────────────────────────────────
        let content_top = top + 54.0;
        let content_h = (bottom - content_top).max(200.0);
        let sidebar_w = 336.0;
        let gap = 20.0;
        let preview_rect = Rect::from_min_size(
            Pos2::new(left, content_top),
            Vec2::new((width - sidebar_w - gap).max(300.0), content_h),
        );
        let side_rect = Rect::from_min_size(
            Pos2::new(preview_rect.max.x + gap, content_top),
            Vec2::new(sidebar_w, content_h),
        );

        // ── Preview card ─────────────────────────────────────────────────────
        card(&p, preview_rect, 16, BG0, BORDER_SOFT);
        let view_rect = Rect::from_min_max(
            Pos2::new(preview_rect.min.x + 16.0, preview_rect.min.y + 16.0),
            Pos2::new(preview_rect.max.x - 16.0, preview_rect.max.y - 52.0),
        );
        let toolbar_rect = Rect::from_min_max(
            Pos2::new(view_rect.min.x + 10.0, view_rect.min.y + 8.0),
            Pos2::new(view_rect.max.x - 10.0, view_rect.min.y + 40.0),
        );
        let canvas_rect = Rect::from_min_max(
            Pos2::new(view_rect.min.x + 10.0, toolbar_rect.max.y + 10.0),
            Pos2::new(view_rect.max.x - 10.0, view_rect.max.y - 10.0),
        );
        // Canvas background inside the preview
        p.rect_filled(view_rect, CornerRadius::same(12), BG0);
        // subtle checkerboard behind the image
        {
            let clip = p.with_clip_rect(view_rect.shrink(1.0));
            let cell = 22.0;
            let cols = (view_rect.width() / cell).ceil() as i32;
            let rows = (view_rect.height() / cell).ceil() as i32;
            for j in 0..rows {
                for i in 0..cols {
                    if (i + j) % 2 == 0 {
                        let r = Rect::from_min_size(
                            Pos2::new(
                                view_rect.min.x + i as f32 * cell,
                                view_rect.min.y + j as f32 * cell,
                            ),
                            Vec2::splat(cell),
                        );
                        clip.rect_filled(
                            r,
                            CornerRadius::ZERO,
                            Color32::from_rgba_unmultiplied(255, 255, 255, 5),
                        );
                    }
                }
            }
            // soft vignette glows
            radial_glow(
                &clip,
                canvas_rect.center(),
                canvas_rect.width().min(canvas_rect.height()) * 0.75,
                CYAN,
                8,
            );
        }
        p.rect_stroke(
            view_rect,
            CornerRadius::same(12),
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );

        let (mw, mh) = self.master_size();
        let fit_scale: f32;

        if self.composed_canvas() {
            // Result preview: show the exact styled PNG that save/copy produces.
            // Text placement uses the same canvas so captions can sit on padding.
            self.ensure_output();
            self.sync_result_texture();
            let tool_cy = toolbar_rect.center().y;
            icon(
                &p,
                if self.canvas_tool.is_text() {
                    Icon::Text
                } else {
                    Icon::Eye
                },
                Rect::from_center_size(
                    Pos2::new(toolbar_rect.min.x + 13.5, tool_cy),
                    Vec2::splat(13.0),
                ),
                MUTED,
                1.5,
            );
            p.text(
                Pos2::new(toolbar_rect.min.x + 26.0, tool_cy),
                Align2::LEFT_CENTER,
                if self.canvas_tool.is_text() {
                    "TEXT"
                } else {
                    "RESULT PREVIEW"
                },
                font_mono(8.5),
                MUTED,
            );
            let (fw, fh) = (self.img.width(), self.img.height());
            p.text(
                Pos2::new(toolbar_rect.max.x, tool_cy),
                Align2::RIGHT_CENTER,
                format!("Exact PNG · {fw} × {fh}"),
                font_mono(10.0),
                MUTED,
            );
            divider(
                &p,
                view_rect.min.x + 12.0,
                view_rect.max.x - 12.0,
                toolbar_rect.max.y + 5.0,
                alpha(BORDER_SOFT, 150),
            );

            let iw = fw.max(1) as f32;
            let ih = fh.max(1) as f32;
            let avail = canvas_rect.shrink(10.0);
            fit_scale = (avail.width() / iw)
                .min(avail.height() / ih)
                .clamp(0.001, 4.0);
            let fit_size = Vec2::new((iw * fit_scale).max(1.0), (ih * fit_scale).max(1.0));
            let fit_rect = Rect::from_center_size(canvas_rect.center(), fit_size);
            self.handle_text_canvas(ui, &ctx, canvas_rect, fit_rect);
            self.sync_result_texture();
            let clip = p.with_clip_rect(canvas_rect);
            // Crisp checkerboard directly behind the result so transparent
            // padding and rounded corners read clearly against it.
            {
                let chk = clip.with_clip_rect(canvas_rect.intersect(fit_rect));
                let cell = 10.0;
                let cols = (fit_rect.width() / cell).ceil() as i32;
                let rows = (fit_rect.height() / cell).ceil() as i32;
                for j in 0..rows {
                    for i in 0..cols {
                        let color = if (i + j) % 2 == 0 {
                            Color32::from_rgb(40, 42, 47)
                        } else {
                            Color32::from_rgb(26, 27, 33)
                        };
                        chk.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(
                                    fit_rect.min.x + i as f32 * cell,
                                    fit_rect.min.y + j as f32 * cell,
                                ),
                                Vec2::splat(cell),
                            ),
                            CornerRadius::ZERO,
                            color,
                        );
                    }
                }
            }
            clip.image(
                self.result_tex.id(),
                fit_rect,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            p.rect_stroke(
                fit_rect,
                CornerRadius::same(1),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 45)),
                StrokeKind::Inside,
            );
            self.draw_label_overlay(&p, canvas_rect, fit_rect);
        } else {
            // Crop stays at the top of the preview. Highlight tools live in the sidebar.
            self.draw_crop_toolbar(ui, &p, toolbar_rect, &ctx);
            divider(
                &p,
                view_rect.min.x + 12.0,
                view_rect.max.x - 12.0,
                toolbar_rect.max.y + 5.0,
                alpha(BORDER_SOFT, 150),
            );

            // Fit the full native master inside the canvas; the crop overlay decides
            // which pixels are kept. Keeping the whole frame visible lets pixels be
            // moved in and out of the crop with the mouse.
            let iw = mw.max(1) as f32;
            let ih = mh.max(1) as f32;
            let avail = canvas_rect.shrink(10.0);
            fit_scale = (avail.width() / iw)
                .min(avail.height() / ih)
                .clamp(0.001, 4.0);
            let fit_size = Vec2::new((iw * fit_scale).max(1.0), (ih * fit_scale).max(1.0));
            let fit_rect = Rect::from_center_size(canvas_rect.center(), fit_size);

            // shadow under the image
            for i in (1..=5).rev() {
                let grow = i as f32 * 2.0;
                p.rect_filled(
                    fit_rect.expand(grow).translate(Vec2::new(0.0, 5.0)),
                    CornerRadius::same(3 + i as u8),
                    Color32::from_rgba_unmultiplied(0, 0, 0, if i > 2 { 18 } else { 26 }),
                );
            }
            let clip = p.with_clip_rect(canvas_rect);
            clip.image(
                self.master_tex.id(),
                fit_rect,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            // crisp 1px border around the image
            p.rect_stroke(
                fit_rect,
                CornerRadius::same(1),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 55)),
                StrokeKind::Inside,
            );

            if self.canvas_tool == CanvasTool::Crop {
                // Interactive crop: drag handles to resize, drag inside to move pixels,
                // drag outside the selection to draw a new freehand/ratio crop.
                self.handle_crop_canvas(ui, &ctx, canvas_rect, fit_rect);
                self.draw_crop_overlay(&p, canvas_rect, fit_rect, true);
            } else {
                self.handle_mark_canvas(ui, &ctx, canvas_rect, fit_rect);
                self.draw_crop_overlay(&p, canvas_rect, fit_rect, false);
            }
            self.draw_marks_overlay(&p, canvas_rect, fit_rect);
        }

        // Crop + output readout top-left of the canvas
        let crop_is_full = self.crop.is_full(mw, mh);
        let styled = !self.decor.is_plain();
        let (final_w, final_h) = self.final_size();
        let readout = if crop_is_full {
            if self.out_w == mw && self.out_h == mh {
                if styled {
                    format!("{} × {}  ·  PNG {} × {}", mw, mh, final_w, final_h)
                } else {
                    format!("{} × {}  ·  FULL FRAME", mw, mh)
                }
            } else if styled {
                format!(
                    "{} × {}  →  OUT {} × {}  →  PNG {} × {}",
                    mw, mh, self.out_w, self.out_h, final_w, final_h
                )
            } else {
                format!("{} × {}  →  OUT {} × {}", mw, mh, self.out_w, self.out_h)
            }
        } else if styled {
            format!(
                "CROP {} × {}  →  OUT {} × {}  →  PNG {} × {}",
                self.crop.w, self.crop.h, self.out_w, self.out_h, final_w, final_h
            )
        } else {
            format!(
                "CROP {} × {}  →  OUT {} × {}",
                self.crop.w, self.crop.h, self.out_w, self.out_h
            )
        };
        badge(
            &p,
            Pos2::new(canvas_rect.min.x + 10.0, canvas_rect.min.y + 10.0),
            Align2::LEFT_TOP,
            &readout,
            Some(if self.canvas_tool.is_text() {
                Icon::Text
            } else if self.composed_canvas() {
                Icon::Eye
            } else {
                Icon::Crop
            }),
            TEXT_SOFT,
            Color32::from_rgba_unmultiplied(17, 19, 24, 215),
            Color32::from_rgba_unmultiplied(255, 255, 255, 32),
        );

        // Saved flash pill top-right of the canvas
        if let Status::Saved(path) = &self.status {
            let flash = self
                .saved_flash
                .map(|t| t.elapsed() < Duration::from_secs(5))
                .unwrap_or(true);
            let _ = path;
            if flash {
                badge(
                    &p,
                    Pos2::new(canvas_rect.max.x - 10.0, canvas_rect.min.y + 10.0),
                    Align2::RIGHT_TOP,
                    "SAVED",
                    Some(Icon::Check),
                    SUCCESS,
                    Color32::from_rgba_unmultiplied(0, 55, 49, 230),
                    alpha(SUCCESS, 150),
                );
                if self
                    .saved_flash
                    .map(|t| t.elapsed() < Duration::from_secs(5))
                    .unwrap_or(false)
                {
                    // Keep the glow visible for a moment, then settle to steady state.
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            }
        }

        // Footer bar inside preview card
        let foot_cy = preview_rect.max.y - 26.0;
        p.text(
            Pos2::new(preview_rect.min.x + 20.0, foot_cy),
            Align2::LEFT_CENTER,
            self.source.title(),
            font_semibold(12.5),
            TEXT_SOFT,
        );
        let w1 = p
            .layout_no_wrap(
                self.source.title().to_owned(),
                font_semibold(12.5),
                TEXT_SOFT,
            )
            .size()
            .x;
        p.circle_filled(
            Pos2::new(preview_rect.min.x + 20.0 + w1 + 12.0, foot_cy),
            2.0,
            self.source.accent(),
        );
        let dims_pos = Pos2::new(preview_rect.min.x + 20.0 + w1 + 22.0, foot_cy);
        let dims_text = format!("{final_w} × {final_h} px  ·  PNG");
        let dims_g = p.layout_no_wrap(dims_text, font_mono(11.5), MUTED);
        let left_end = dims_pos.x + dims_g.size().x;
        p.galley(
            Pos2::new(dims_pos.x, foot_cy - dims_g.size().y / 2.0),
            dims_g,
            MUTED,
        );

        // Footer toggle: crop editor vs. exact styled result preview.
        let toggle_w = 122.0;
        let toggle_h = 24.0;
        let toggle_rect = Rect::from_min_size(
            Pos2::new(
                preview_rect.max.x - 20.0 - toggle_w,
                foot_cy - toggle_h / 2.0,
            ),
            Vec2::new(toggle_w, toggle_h),
        );
        let toggle_resp = ui.interact(
            toggle_rect,
            ui.scope_id().with("result_preview_toggle"),
            Sense::click(),
        );
        if toggle_resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        let (tfill, tborder, tfg) = choice_colors(self.composed_canvas(), toggle_resp.hovered());
        p.rect_filled(
            toggle_rect,
            CornerRadius::same(pill_radius(toggle_h)),
            tfill,
        );
        if !self.composed_canvas() {
            p.rect_stroke(
                toggle_rect,
                CornerRadius::same(pill_radius(toggle_h)),
                Stroke::new(1.0, tborder),
                StrokeKind::Inside,
            );
        }
        icon(
            &p,
            Icon::Eye,
            Rect::from_center_size(
                Pos2::new(toggle_rect.min.x + 16.0, foot_cy),
                Vec2::splat(13.0),
            ),
            tfg,
            1.5,
        );
        p.text(
            Pos2::new(toggle_rect.min.x + 27.0, foot_cy),
            Align2::LEFT_CENTER,
            if self.composed_canvas() {
                "Back to crop"
            } else {
                "Result preview"
            },
            font_semibold(11.0),
            tfg,
        );
        let toggle_tip = if self.composed_canvas() {
            "Return to the crop editor"
        } else {
            "Preview the exact styled image that will be saved or copied"
        };
        Self::mark_focus(&toggle_resp, &p, toggle_rect, 8);
        if toggle_resp.on_hover_text(toggle_tip).clicked() {
            if self.composed_canvas() {
                if self.canvas_tool.is_text() {
                    self.set_canvas_tool(&ctx, CanvasTool::Crop);
                } else {
                    self.show_result = false;
                }
            } else {
                self.show_result = true;
                self.ensure_output();
            }
            ctx.request_repaint();
        }

        // Footer hint fits between the dimensions and the preview toggle.
        let hint_right = toggle_rect.min.x - 12.0;
        let hint_avail = (hint_right - left_end - 10.0).max(0.0);
        if self.composed_canvas() {
            let hint = if self.canvas_tool.is_text() {
                "click to add text  ·  drag a caption to move or resize it"
            } else if !self.labels.is_empty() {
                "drag a caption to move or resize it  ·  exact save output"
            } else {
                "exact save output · checkerboard shows transparency"
            };
            let g = p.layout_no_wrap(hint.to_owned(), font_mono(9.5), MUTED);
            if g.size().x <= hint_avail {
                p.galley(
                    Pos2::new(hint_right - g.size().x, foot_cy - g.size().y / 2.0),
                    g,
                    MUTED,
                );
            }
        } else {
            let candidates = if self.canvas_tool == CanvasTool::Crop {
                vec![
                    format!(
                        "drag inside to move pixels  ·  fit {:.0}%",
                        fit_scale * 100.0
                    ),
                    format!("drag inside to move  ·  fit {:.0}%", fit_scale * 100.0),
                    format!("fit {:.0}%", fit_scale * 100.0),
                ]
            } else if self.canvas_tool == CanvasTool::Circle && self.circle_ellipse {
                vec![
                    format!(
                        "drag an ellipse  ·  Shift locks a circle  ·  fit {:.0}%",
                        fit_scale * 100.0
                    ),
                    format!("drag an ellipse  ·  fit {:.0}%", fit_scale * 100.0),
                    format!("fit {:.0}%", fit_scale * 100.0),
                ]
            } else if self.canvas_tool == CanvasTool::Circle {
                vec![
                    format!(
                        "drag to circle  ·  Shift locks a circle  ·  fit {:.0}%",
                        fit_scale * 100.0
                    ),
                    format!("click a mark to edit  ·  fit {:.0}%", fit_scale * 100.0),
                    format!("fit {:.0}%", fit_scale * 100.0),
                ]
            } else if self.box_square {
                vec![
                    format!(
                        "drag a square  ·  click a mark to move or resize  ·  fit {:.0}%",
                        fit_scale * 100.0
                    ),
                    format!("click a mark to edit  ·  fit {:.0}%", fit_scale * 100.0),
                    format!("fit {:.0}%", fit_scale * 100.0),
                ]
            } else {
                vec![
                    format!(
                        "drag any box  ·  click a mark to move or resize  ·  fit {:.0}%",
                        fit_scale * 100.0
                    ),
                    format!("click a mark to edit  ·  fit {:.0}%", fit_scale * 100.0),
                    format!("fit {:.0}%", fit_scale * 100.0),
                ]
            };
            for hint in candidates {
                let g = p.layout_no_wrap(hint.clone(), font_mono(10.0), MUTED);
                if g.size().x <= hint_avail {
                    p.galley(
                        Pos2::new(hint_right - g.size().x, foot_cy - g.size().y / 2.0),
                        g,
                        MUTED,
                    );
                    break;
                }
            }
        }

        // ── Sidebar ──────────────────────────────────────────────────────────
        card(&p, side_rect, 16, BG2, BORDER_SOFT);
        let sidebar_view = Rect::from_min_max(
            Pos2::new(side_rect.min.x + 22.0, side_rect.min.y + 22.0),
            Pos2::new(side_rect.max.x - 14.0, side_rect.max.y - 20.0),
        );
        let compact = sidebar_view.height() < 640.0;
        let footer_h = sidebar_footer_height(compact);
        let footer_gap = 10.0;
        let footer_top = (sidebar_view.max.y - footer_h).max(sidebar_view.min.y + 96.0);
        let footer_rect =
            Rect::from_min_max(Pos2::new(sidebar_view.min.x, footer_top), sidebar_view.max);
        let scroll_rect = Rect::from_min_max(
            sidebar_view.min,
            Pos2::new(
                sidebar_view.max.x,
                (footer_rect.min.y - footer_gap).max(sidebar_view.min.y + 48.0),
            ),
        );
        let mut side_action: Option<Action> = None;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(scroll_rect)
                .layout(Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_clip_rect(scroll_rect.intersect(ui.clip_rect()));
                ScrollArea::vertical()
                    .id_salt("preview_sidebar_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        side_action = self.draw_sidebar(ui, scroll_rect, compact);
                    });
            },
        );
        p.line_segment(
            [
                Pos2::new(sidebar_view.min.x, footer_rect.min.y - footer_gap / 2.0),
                Pos2::new(
                    sidebar_view.max.x - 8.0,
                    footer_rect.min.y - footer_gap / 2.0,
                ),
            ],
            Stroke::new(1.0, BORDER_SOFT),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(footer_rect)
                .layout(Layout::top_down(egui::Align::Min)),
            |ui| {
                if let Some(footer_action) = self.draw_sidebar_footer(ui, footer_rect, compact) {
                    side_action = Some(footer_action);
                }
            },
        );
        if side_action.is_some() {
            action = side_action;
        }

        if self.show_help {
            // Draw after the sidebar so the panel sits in the centre of the
            // whole preview, not under the review column.
            let _ = ui.interact(
                rect,
                ui.scope_id().with("preview_help_shield"),
                Sense::click(),
            );
            crate::launcher::draw_help_panel(&p, rect);
        }

        if matches!(self.status, Status::ConfirmDiscard) {
            if let Some(dialog_action) = self.draw_discard_dialog(ui, &p, rect) {
                action = Some(dialog_action);
            }
        }

        action
    }

    fn draw_discard_dialog(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        screen: Rect,
    ) -> Option<Action> {
        p.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(4, 7, 12, 196));
        let panel_w = 440.0_f32.min(screen.width() - 48.0);
        let panel_h = 208.0_f32.min(screen.height() - 40.0);
        let panel = Rect::from_center_size(screen.center(), Vec2::new(panel_w, panel_h));
        let shield = ui.interact(
            screen,
            ui.scope_id().with("preview_discard_shield"),
            Sense::click(),
        );
        card(p, panel, 16, CARD, BORDER);

        let tile = Rect::from_min_size(
            Pos2::new(panel.min.x + 22.0, panel.min.y + 22.0),
            Vec2::splat(40.0),
        );
        p.rect_filled(tile, CornerRadius::same(12), alpha(WARN, 28));
        p.rect_stroke(
            tile,
            CornerRadius::same(12),
            Stroke::new(1.0, alpha(WARN, 90)),
            StrokeKind::Inside,
        );
        icon(p, Icon::Alert, tile.shrink(10.0), WARN, 1.9);

        p.text(
            Pos2::new(tile.max.x + 14.0, panel.min.y + 24.0),
            Align2::LEFT_TOP,
            "Discard this capture?",
            font_bold(18.0),
            TEXT,
        );
        let body = match self.discard_intent {
            DiscardIntent::Close => {
                "This screenshot has not been saved or copied. Discard it and close the preview?"
            }
            DiscardIntent::NewCapture => {
                "This screenshot has not been saved or copied. Discard it and start a new capture?"
            }
        };
        let body_galley = p.layout(
            body.to_owned(),
            font_regular(13.0),
            MUTED,
            panel.width() - 98.0,
        );
        p.galley(
            Pos2::new(tile.max.x + 14.0, panel.min.y + 50.0),
            body_galley,
            MUTED,
        );

        let btn_h = 38.0;
        let btn_gap = 10.0;
        let btn_y = panel.max.y - 22.0 - btn_h;
        let btn_w = ((panel.width() - 44.0 - btn_gap) * 0.5).max(120.0);
        let keep_rect = Rect::from_min_size(
            Pos2::new(panel.min.x + 22.0, btn_y),
            Vec2::new(btn_w, btn_h),
        );
        let discard_rect = Rect::from_min_size(
            Pos2::new(keep_rect.max.x + btn_gap, btn_y),
            Vec2::new(btn_w, btn_h),
        );
        let keep = button(
            ui,
            keep_rect,
            "discard_keep",
            ButtonSpec::secondary("Keep editing", None).centered(),
        );
        let discard = button(
            ui,
            discard_rect,
            "discard_confirm",
            ButtonSpec::primary("Discard", None).centered(),
        );

        if discard.clicked() {
            return Some(match self.discard_intent {
                DiscardIntent::Close => Action::Close,
                DiscardIntent::NewCapture => Action::DiscardNewCapture,
            });
        }
        let backdrop = shield.clicked()
            && ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pos| !panel.contains(pos));
        if keep.clicked() || backdrop {
            self.dismiss_discard(ui.ctx());
        }
        None
    }

    /// Scrollable sidebar: output size, highlight, and collapsed decoration rows.
    fn draw_sidebar(&mut self, ui: &mut Ui, viewport: Rect, compact: bool) -> Option<Action> {
        let ctx = ui.ctx().clone();
        let origin = ui.cursor().min;
        let p = ui.painter().with_clip_rect(ui.clip_rect());
        let inner_x = origin.x;
        let inner_w = (viewport.width() - 8.0).max(100.0);
        let inner_top = origin.y;
        let gap = 8.0;
        let mut y = inner_top;

        // Heading
        p.text(
            Pos2::new(inner_x, y),
            Align2::LEFT_TOP,
            "Preview and finish",
            font_semibold(20.0),
            TEXT,
        );
        p.text(
            Pos2::new(inner_x, y + 28.0),
            Align2::LEFT_TOP,
            "Local only. Nothing is saved until you save.",
            font_regular(12.5),
            MUTED,
        );
        y += if compact { 42.0 } else { 44.0 };
        y += 8.0;

        // Output size editor: dimensions are rendered from the native master
        // capture, so they can be changed freely before saving or copying.
        let panel_h = if compact { 94.0 } else { 98.0 };
        let panel_rect = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, panel_h));
        self.draw_output_panel(ui, &p, panel_rect, &ctx, compact);
        y += panel_h + gap;

        // Highlight marks: circle stroke or box, with line style.
        let highlight_h = highlight_panel_height(self.canvas_tool);
        let highlight_rect =
            Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, highlight_h));
        self.draw_highlight_panel(ui, &p, highlight_rect, &ctx);
        y += highlight_h + gap;

        let text_row =
            Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, SECTION_ROW_H));
        if Self::draw_section_row(
            ui,
            &p,
            text_row,
            &ctx,
            "text_section",
            &text_summary(self.labels.len()),
            self.text_open,
            "Show caption text, fonts, plate colour, and opacity",
        ) {
            self.text_open = !self.text_open;
        }
        y += SECTION_ROW_H;
        if self.text_open {
            y += 8.0;
            let text_rect =
                Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, TEXT_PANEL_H));
            self.draw_text_panel(ui, &p, text_rect, &ctx);
            y += TEXT_PANEL_H;
        }
        y += gap;

        let style_row =
            Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, SECTION_ROW_H));
        if Self::draw_section_row(
            ui,
            &p,
            style_row,
            &ctx,
            "style_section",
            &style_summary(&self.decor),
            self.style_open,
            "Show background, corners, and border",
        ) {
            self.style_open = !self.style_open;
        }
        y += SECTION_ROW_H;
        if self.style_open {
            y += 8.0;
            let style_rect =
                Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, STYLE_PANEL_H));
            self.draw_style_panel(ui, &p, style_rect, &ctx);
            y += STYLE_PANEL_H;
        }
        y += gap;

        let shadow_row =
            Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, SECTION_ROW_H));
        if Self::draw_section_row(
            ui,
            &p,
            shadow_row,
            &ctx,
            "shadow_section",
            &shadow_summary(&self.decor),
            self.shadow_open,
            "Show drop shadow controls",
        ) {
            self.shadow_open = !self.shadow_open;
        }
        y += SECTION_ROW_H;
        if self.shadow_open {
            y += 8.0;
            let shadow_h = shadow_panel_height(self.decor.shadow_enabled);
            let shadow_rect =
                Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, shadow_h));
            self.draw_shadow_panel(ui, &p, shadow_rect, &ctx);
            y += shadow_h;
        }
        y += gap;

        let browser_row =
            Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, SECTION_ROW_H));
        if Self::draw_section_row(
            ui,
            &p,
            browser_row,
            &ctx,
            "browser_section",
            &browser_summary(&self.decor),
            self.browser_open,
            "Show browser window mockup controls",
        ) {
            self.browser_open = !self.browser_open;
        }
        y += SECTION_ROW_H;
        if self.browser_open {
            y += 8.0;
            let browser_h = browser_panel_height(self.decor.browser_enabled);
            let browser_rect =
                Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, browser_h));
            self.draw_browser_panel(ui, &p, browser_rect, &ctx);
            y += browser_h;
        }
        y += gap;

        let fm_row = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, SECTION_ROW_H));
        if Self::draw_section_row(
            ui,
            &p,
            fm_row,
            &ctx,
            "fm_section",
            &fm_summary(&self.decor),
            self.fm_open,
            "Show file-manager window mockup controls",
        ) {
            self.fm_open = !self.fm_open;
        }
        y += SECTION_ROW_H;
        if self.fm_open {
            y += 8.0;
            let fm_h = fm_panel_height(self.decor.fm_enabled);
            let fm_rect = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, fm_h));
            self.draw_fm_panel(ui, &p, fm_rect, &ctx);
            y += fm_h;
        }
        y += gap;

        // File name
        p.text(
            Pos2::new(inner_x, y),
            Align2::LEFT_TOP,
            "FILE NAME",
            font_mono(9.0),
            MUTED,
        );
        let label_h = 12.0;
        y += label_h + if compact { 4.0 } else { 6.0 };
        let field_h = if compact { 36.0 } else { 40.0 };
        let name_field = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, field_h));
        self.text_field(ui, &p, name_field, FieldKind::Filename);
        y += field_h + 8.0;

        // Folder
        p.text(
            Pos2::new(inner_x, y),
            Align2::LEFT_TOP,
            "SAVE FOLDER",
            font_mono(9.0),
            MUTED,
        );
        y += label_h + if compact { 4.0 } else { 6.0 };
        let browse_w = field_h;
        let folder_field = Rect::from_min_size(
            Pos2::new(inner_x, y),
            Vec2::new(inner_w - browse_w - 8.0, field_h),
        );
        self.text_field(ui, &p, folder_field, FieldKind::Folder);
        let browse_rect = Rect::from_min_size(
            Pos2::new(inner_x + inner_w - browse_w, y),
            Vec2::new(browse_w, field_h),
        );
        let mut action: Option<Action> = None;
        let resp = button(
            ui,
            browse_rect,
            "browse_folder",
            ButtonSpec::secondary("", Some(Icon::Folder)).centered(),
        );
        if resp.on_hover_text("Choose a folder").clicked() {
            action = Some(Action::BrowseFolder);
        }
        y += field_h + gap;

        let status_rect = Rect::from_min_size(
            Pos2::new(inner_x, y),
            Vec2::new(inner_w, if compact { 84.0 } else { 92.0 }),
        );
        self.draw_status(&p, status_rect);
        y += status_rect.height();

        // Make the scroll area's content reflect the full manually laid-out
        // height. `expand_to_include_rect` is absolute, unlike `set_min_height`,
        // which would add its height below the last text-edit cursor.
        ui.expand_to_include_rect(Rect::from_min_size(
            Pos2::new(inner_x, inner_top),
            Vec2::new(inner_w, (y - inner_top).max(1.0)),
        ));

        action
    }

    fn draw_section_row(
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        ctx: &egui::Context,
        id: &str,
        summary: &str,
        open: bool,
        tip: &str,
    ) -> bool {
        let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
        if resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        let (fill, border, fg) = if open {
            (alpha(ACCENT, 22), alpha(ACCENT, 160), TEXT)
        } else if resp.hovered() {
            (BG3, alpha(ACCENT, 120), TEXT)
        } else {
            (BG2, BORDER_SOFT, TEXT)
        };
        p.rect_filled(rect, CornerRadius::same(12), fill);
        p.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(if open { 1.2 } else { 1.0 }, border),
            StrokeKind::Inside,
        );
        p.text(
            Pos2::new(rect.min.x + 12.0, rect.center().y),
            Align2::LEFT_CENTER,
            summary,
            font_semibold(12.0),
            fg,
        );
        let chev = Rect::from_center_size(
            Pos2::new(rect.max.x - 16.0, rect.center().y),
            Vec2::splat(10.0),
        );
        let chev_color = if open { ACCENT_HOT } else { MUTED };
        if open {
            p.line_segment(
                [
                    Pos2::new(chev.min.x, chev.center().y - 2.0),
                    Pos2::new(chev.center().x, chev.center().y + 2.5),
                ],
                Stroke::new(1.4, chev_color),
            );
            p.line_segment(
                [
                    Pos2::new(chev.center().x, chev.center().y + 2.5),
                    Pos2::new(chev.max.x, chev.center().y - 2.0),
                ],
                Stroke::new(1.4, chev_color),
            );
        } else {
            p.line_segment(
                [
                    Pos2::new(chev.center().x - 2.0, chev.min.y),
                    Pos2::new(chev.center().x + 2.5, chev.center().y),
                ],
                Stroke::new(1.4, chev_color),
            );
            p.line_segment(
                [
                    Pos2::new(chev.center().x + 2.5, chev.center().y),
                    Pos2::new(chev.center().x - 2.0, chev.max.y),
                ],
                Stroke::new(1.4, chev_color),
            );
        }
        Self::mark_focus(&resp, p, rect, 12);
        resp.on_hover_text(tip).clicked()
    }

    /// Pinned save footer: Save, Save As, Copy, and New capture.
    fn draw_sidebar_footer(
        &mut self,
        ui: &mut Ui,
        viewport: Rect,
        compact: bool,
    ) -> Option<Action> {
        let origin = ui.cursor().min;
        let inner_x = origin.x;
        let inner_w = (viewport.width() - 8.0).max(100.0);
        let mut action: Option<Action> = None;
        let mut y = origin.y;

        let save_h = if compact { 44.0 } else { 48.0 };
        let save_rect = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, save_h));
        let confirming = matches!(self.status, Status::ConfirmOverwrite { .. });
        let save_label = if confirming {
            "Click again to overwrite"
        } else {
            "Save PNG"
        };
        let save_icon = if confirming {
            Some(Icon::Alert)
        } else {
            Some(Icon::Save)
        };
        let resp = button(
            ui,
            save_rect,
            "save_png",
            ButtonSpec::primary(save_label, save_icon).shortcut("Ctrl+S"),
        );
        if resp.clicked() {
            action = Some(Action::Save);
        }
        y += save_h + if compact { 8.0 } else { 10.0 };

        let row_h = if compact { 38.0 } else { 42.0 };
        let row_gap = 10.0;
        let half_w = (inner_w - row_gap) / 2.0;
        let save_as_rect = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(half_w, row_h));
        let copy_rect = Rect::from_min_size(
            Pos2::new(inner_x + half_w + row_gap, y),
            Vec2::new(half_w, row_h),
        );
        if button(
            ui,
            save_as_rect,
            "save_as",
            ButtonSpec::secondary("Save As…", Some(Icon::Save)),
        )
        .clicked()
        {
            action = Some(Action::SaveAs);
        }
        if button(
            ui,
            copy_rect,
            "copy_image",
            ButtonSpec::secondary("Copy", Some(Icon::Copy)),
        )
        .clicked()
        {
            action = Some(Action::Copy);
        }
        y += row_h + if compact { 6.0 } else { 10.0 };

        let new_h = if compact { 34.0 } else { 38.0 };
        let new_rect = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, new_h));
        if button(
            ui,
            new_rect,
            "new_capture",
            ButtonSpec::ghost("New capture", Some(Icon::Refresh)).shortcut("Ctrl+N"),
        )
        .clicked()
        {
            action = Some(Action::NewCapture);
        }

        action
    }

    fn text_field(&mut self, ui: &mut Ui, p: &egui::Painter, rect: Rect, kind: FieldKind) {
        p.rect_filled(rect, CornerRadius::same(9), BG0);
        // The inner margin must live on an explicit frame; setting `.frame(NONE)`
        // together with `.margin(...)` ignores the margin in egui 0.38, which
        // left the text glued to the left edge and sitting too low.
        let vpad = (((rect.height() - 22.0) * 0.5).round() as i8).clamp(4, 16);
        let field_frame = egui::Frame::NONE.inner_margin(Margin::symmetric(12, vpad));
        let resp = match kind {
            FieldKind::Filename => {
                let te = egui::TextEdit::singleline(&mut self.filename)
                    .frame(field_frame)
                    .font(font_regular(13.0))
                    .text_color(TEXT)
                    .desired_width(rect.width() - 24.0)
                    .clip_text(true)
                    .align(Align2::LEFT_CENTER)
                    .hint_text(egui::RichText::new("screenshot.png").color(MUTED));
                ui.put(rect, te)
            }
            FieldKind::Folder => {
                let te = egui::TextEdit::singleline(&mut self.folder)
                    .frame(field_frame)
                    .font(font_regular(12.5))
                    .text_color(TEXT)
                    .desired_width(rect.width() - 24.0)
                    .clip_text(true)
                    .align(Align2::LEFT_CENTER)
                    .hint_text(egui::RichText::new("~/Pictures/Screenshots").color(MUTED));
                ui.put(rect, te)
            }
        };
        let focused = resp.has_focus();
        if focused {
            p.rect_stroke(
                rect.expand(2.5),
                CornerRadius::same(12),
                Stroke::new(1.5, alpha(ACCENT, 45)),
                StrokeKind::Inside,
            );
        }
        let border = if focused {
            ACCENT
        } else if resp.hovered() {
            alpha(ACCENT, 150)
        } else {
            BORDER
        };
        p.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
    }
}

fn clamp_header(text: &mut String) {
    if text.chars().count() > MAX_HEADER_CHARS {
        *text = text.chars().take(MAX_HEADER_CHARS).collect();
    }
}

#[derive(Clone, Copy)]
enum FieldKind {
    Filename,
    Folder,
}

impl eframe::App for PreviewApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Close can arrive on a logic-only pass, before ui runs.
        self.intercept_close(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Automated save path (used by tests): save once, show the success
        // state briefly, then close with a status code.
        // `--auto-save` is an unattended test hook and overwrites an existing
        // file without the Save / Save As confirmation.
        if let Some(path) = self.auto_save.clone() {
            if !self.auto_done {
                self.auto_done = true;
                let path = save::ensure_png_extension(path);
                match self.write_image(&path) {
                    Ok(()) => {
                        self.mark_saved(path);
                        self.auto_code = 0;
                    }
                    Err(e) => {
                        self.status = Status::Error(e);
                        self.auto_code = 1;
                    }
                }
            }
            if self.started.elapsed() >= Duration::from_millis(self.auto_exit_ms) {
                self.finish(&ctx, self.auto_code);
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }

        let mut action: Option<Action> = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG1))
            .show(ui, |ui| {
                action = self.draw_ui(ui);
            });

        if let Some(a) = action {
            self.handle_action(a, &ctx);
            ctx.request_repaint();
        }

        self.intercept_close(&ctx);
    }
}

pub fn run(opts: PreviewOptions) -> Result<i32, String> {
    if std::env::var("RUSTSHOT_FAIL_WINDOW").ok().as_deref() == Some("preview") {
        return Err("Could not open the preview window: forced window-start failure.".to_owned());
    }
    let master = image::open(&opts.image_path)
        .map_err(|e| format!("Could not open the captured image: {e}"))?
        .to_rgba8();
    if master.width() == 0 || master.height() == 0 {
        return Err("The captured image is empty.".to_owned());
    }
    let native_w = master.width();
    let native_h = master.height();
    let (out_w, out_h) = opts.resolution.target_size(native_w, native_h);
    let base_img = Resolution::resize_to(&master, out_w, out_h);
    let img = base_img.clone();
    let output_mode = if opts.resolution == Resolution::HighRes {
        OutputMode::Native
    } else {
        OutputMode::Preset(opts.resolution)
    };

    let (folder, filename) = if let Some(path) = &opts.auto_save {
        let path = save::ensure_png_extension(path.clone());
        let folder = path
            .parent()
            .map(|p| save::pretty_folder(&p.to_string_lossy()))
            .unwrap_or_else(|| {
                save::pretty_folder(&save::default_pictures_dir().to_string_lossy())
            });
        let filename = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(save::default_filename);
        (folder, filename)
    } else {
        (
            save::pretty_folder(&save::default_pictures_dir().to_string_lossy()),
            save::unused_filename(&save::default_pictures_dir(), &save::default_filename()),
        )
    };

    let code: Arc<Mutex<Option<i32>>> = Arc::new(Mutex::new(None));
    let app_code = code.clone();
    let auto_exit = opts.auto_exit_ms.unwrap_or(350).max(60);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RustShot — Preview")
            .with_app_id("rustshot-preview")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1100.0, 680.0])
            .with_resizable(true)
            .with_icon(theme::app_icon()),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "RustShot",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            let color_image = egui::ColorImage::from_rgba_unmultiplied(
                [master.width() as usize, master.height() as usize],
                master.as_raw(),
            );
            let master_tex = cc.egui_ctx.load_texture(
                "rustshot-preview-master",
                color_image,
                TextureOptions::LINEAR,
            );
            let result_image = egui::ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            let result_tex = cc.egui_ctx.load_texture(
                "rustshot-preview-result",
                result_image,
                TextureOptions::LINEAR,
            );
            Ok(Box::new(PreviewApp {
                master,
                master_tex,
                base_img,
                base_dirty: false,
                img,
                source: opts.source,
                folder,
                filename,
                crop: CropRect::full(native_w, native_h),
                crop_aspect: CropAspect::Free,
                crop_drag: None,
                canvas_tool: CanvasTool::Crop,
                mark_style: MarkStyle::default(),
                box_square: false,
                circle_ellipse: false,
                marks: Vec::new(),
                mark_draft: None,
                selected_mark: None,
                mark_edit: None,
                labels: Vec::new(),
                label_style: LabelStyle::default(),
                label_draft: String::new(),
                selected_label: None,
                label_edit: None,
                output_mode,
                output_dirty: false,
                out_w,
                out_h,
                width_text: out_w.to_string(),
                height_text: out_h.to_string(),
                aspect_locked: true,
                decor: Decor::default(),
                sliders: SliderState::default(),
                style_open: false,
                shadow_open: false,
                browser_open: false,
                fm_open: false,
                text_open: false,
                show_result: false,
                result_tex,
                output_version: 1,
                result_tex_version: 1,
                status: Status::None,
                just_saved: None,
                kept_capture: false,
                saved_flash: None,
                code: app_code,
                auto_save: opts.auto_save,
                auto_exit_ms: auto_exit,
                auto_done: false,
                auto_code: 0,
                started: Instant::now(),
                show_help: false,
                discard_intent: DiscardIntent::Close,
            }))
        }),
    )
    .map_err(|e| format!("Could not open the preview window: {e}"))?;

    let result = code.lock().ok().and_then(|c| *c).unwrap_or(0);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_parse_maps_full_and_defaults_to_region() {
        assert_eq!(Source::parse("full"), Source::Full);
        assert_eq!(Source::parse("FULL"), Source::Full);
        assert_eq!(Source::parse("region"), Source::Region);
        assert_eq!(Source::parse("anything"), Source::Region);
        assert_eq!(Source::parse(""), Source::Region);
        assert_eq!(Source::parse("window"), Source::Window);
        assert_eq!(Source::parse_cli("full").unwrap(), Source::Full);
        assert_eq!(Source::parse_cli("region").unwrap(), Source::Region);
        assert_eq!(Source::parse_cli("window").unwrap(), Source::Window);
        let err = Source::parse_cli("desktop").unwrap_err();
        assert!(err.contains("desktop"), "unexpected error: {err}");
        assert!(err.contains("full"), "unexpected error: {err}");
        assert!(err.contains("region"), "unexpected error: {err}");
        assert!(err.contains("window"), "unexpected error: {err}");
    }

    #[test]
    fn discard_confirm_asks_until_the_capture_is_kept() {
        assert!(needs_discard_confirm(false));
        assert!(!needs_discard_confirm(true));
    }

    #[test]
    fn slider_typed_values_clamp_and_keep_current_on_invalid_input() {
        assert_eq!(parse_slider_value("42", 10, 100), 42);
        assert_eq!(parse_slider_value(" 7 ", 10, 100), 7);
        assert_eq!(parse_slider_value("250", 10, 100), 100);
        assert_eq!(parse_slider_value("", 10, 100), 10);
        assert_eq!(parse_slider_value("abc", 10, 100), 10);
    }

    #[test]
    fn escape_dismisses_a_prompt_before_the_close_rule() {
        assert_eq!(
            escape_action(true, &Status::None, false),
            EscapeAction::CloseHelp
        );
        assert_eq!(
            escape_action(
                false,
                &Status::ConfirmOverwrite {
                    path: PathBuf::from("/tmp/shot.png"),
                    name: "shot.png".to_owned(),
                },
                false
            ),
            EscapeAction::DismissPrompt
        );
        assert_eq!(
            escape_action(false, &Status::Error("disk".to_owned()), false),
            EscapeAction::DismissPrompt
        );
        assert_eq!(
            escape_action(false, &Status::None, false),
            EscapeAction::AskDiscard
        );
        assert_eq!(
            escape_action(false, &Status::ConfirmDiscard, false),
            EscapeAction::DismissPrompt
        );
        assert_eq!(
            escape_action(true, &Status::ConfirmDiscard, false),
            EscapeAction::DismissPrompt
        );
        assert_eq!(
            escape_action(false, &Status::Copied, true),
            EscapeAction::ClosePreview
        );
        assert!(close_request_asks(false, false));
        assert!(!close_request_asks(true, false));
        assert!(!close_request_asks(false, true));
    }

    #[test]
    fn decoration_summaries_show_the_current_state() {
        let mut decor = Decor::default();
        assert_eq!(style_summary(&decor), "Style · Solid");
        assert_eq!(shadow_summary(&decor), "Shadow · Off");
        assert_eq!(browser_summary(&decor), "Browser · Off");
        assert_eq!(fm_summary(&decor), "File manager · Off");
        decor.bg_mode = BgMode::Gradient;
        decor.shadow_enabled = true;
        decor.browser_enabled = true;
        assert_eq!(style_summary(&decor), "Style · Gradient");
        assert_eq!(shadow_summary(&decor), "Shadow · On");
        assert_eq!(
            browser_summary(&decor),
            format!("Browser · {}", decor.browser_kind.name())
        );
        decor.browser_enabled = false;
        decor.fm_enabled = true;
        assert_eq!(
            fm_summary(&decor),
            format!("File manager · {}", decor.fm_kind.name())
        );
        decor.bg_mode = BgMode::Transparent;
        assert_eq!(style_summary(&decor), "Style · None");
        assert_eq!(text_summary(0), "Text");
        assert_eq!(text_summary(2), "Text · 2");
    }

    #[test]
    fn highlight_panel_grows_for_circle_and_box_options() {
        assert!(
            highlight_panel_height(CanvasTool::Crop) < highlight_panel_height(CanvasTool::Circle)
        );
        assert_eq!(
            highlight_panel_height(CanvasTool::Circle),
            highlight_panel_height(CanvasTool::Box)
        );
        assert_eq!(
            highlight_panel_height(CanvasTool::Text),
            highlight_panel_height(CanvasTool::Crop)
        );
        assert!(CanvasTool::Text.is_text());
        assert!(!CanvasTool::Text.is_highlight());
    }

    #[test]
    fn collapsed_decoration_rows_hide_off_details_until_opened() {
        assert_eq!(shadow_panel_height(false), SHADOW_OFF_H);
        assert_eq!(shadow_panel_height(true), SHADOW_PANEL_H);
        assert!(shadow_panel_height(false) < shadow_panel_height(true));
        assert_eq!(browser_panel_height(false), BROWSER_OFF_H);
        assert_eq!(fm_panel_height(false), FM_OFF_H);
        assert!(sidebar_footer_height(true) < sidebar_footer_height(false));
    }
}
