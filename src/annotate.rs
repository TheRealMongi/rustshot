//! Screenshot highlight marks: freehand circle strokes, ellipses, and boxes.
//!
//! Marks are stored in native master pixels. Export maps them through the
//! current crop and output size, then paints them onto the resized screenshot
//! before styling. Coverage is accumulated per mark so joints stay even, then
//! blended once with the mark colour and opacity.

use image::{Rgba, RgbaImage};

use crate::crop::{CropHandle, CropRect};
use crate::decor::Rgb;

pub const MIN_THICKNESS: u32 = 1;
pub const MAX_THICKNESS: u32 = 24;
pub const DEFAULT_THICKNESS: u32 = 4;
pub const MIN_OPACITY: u32 = 20;
pub const MAX_OPACITY: u32 = 100;
pub const DEFAULT_OPACITY: u32 = 100;
/// Fill uses a fraction of the stroke opacity so the screenshot stays readable.
pub const FILL_OPACITY_SCALE: f32 = 0.38;
/// Smallest width or height a highlight may keep while it is resized.
pub const MIN_MARK_SIZE: f32 = 3.0;

pub struct ColorPreset {
    pub name: &'static str,
    pub color: Rgb,
}

pub const COLOR_PRESETS: [ColorPreset; 8] = [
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
        name: "White",
        color: [255, 255, 255],
    },
    ColorPreset {
        name: "Black",
        color: [16, 18, 22],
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
pub struct MarkStyle {
    pub color: Rgb,
    pub thickness: u32,
    pub opacity: u32,
    pub fill: bool,
}

impl Default for MarkStyle {
    fn default() -> Self {
        Self {
            color: COLOR_PRESETS[0].color,
            thickness: DEFAULT_THICKNESS,
            opacity: DEFAULT_OPACITY,
            fill: false,
        }
    }
}

impl MarkStyle {
    pub fn clamped(self) -> Self {
        Self {
            color: self.color,
            thickness: self.thickness.clamp(MIN_THICKNESS, MAX_THICKNESS),
            opacity: self.opacity.clamp(MIN_OPACITY, MAX_OPACITY),
            fill: self.fill,
        }
    }

    pub fn stroke_alpha(self) -> f32 {
        self.clamped().opacity as f32 / 100.0
    }

    pub fn fill_alpha(self) -> f32 {
        (self.stroke_alpha() * FILL_OPACITY_SCALE).clamp(0.08, 0.55)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Freehand {
        points: Vec<(f32, f32)>,
        style: MarkStyle,
    },
    Box {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        style: MarkStyle,
    },
    Ellipse {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        style: MarkStyle,
    },
}

impl Mark {
    pub fn style(&self) -> MarkStyle {
        match self {
            Mark::Freehand { style, .. }
            | Mark::Box { style, .. }
            | Mark::Ellipse { style, .. } => *style,
        }
    }

    pub fn set_thickness(&mut self, thickness: u32) {
        let thickness = thickness.clamp(MIN_THICKNESS, MAX_THICKNESS);
        match self {
            Mark::Freehand { style, .. }
            | Mark::Box { style, .. }
            | Mark::Ellipse { style, .. } => {
                style.thickness = thickness;
            }
        }
    }

    pub fn set_color(&mut self, color: Rgb) {
        match self {
            Mark::Freehand { style, .. }
            | Mark::Box { style, .. }
            | Mark::Ellipse { style, .. } => {
                style.color = color;
            }
        }
    }

    /// Axis-aligned bounds in master pixels, with `x0 <= x1` and `y0 <= y1`.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        match self {
            Mark::Freehand { points, .. } => point_bounds(points),
            Mark::Box { x0, y0, x1, y1, .. } | Mark::Ellipse { x0, y0, x1, y1, .. } => {
                (x0.min(*x1), y0.min(*y1), x0.max(*x1), y0.max(*y1))
            }
        }
    }

    /// Move the mark by `(dx, dy)`, keeping its bounds inside the given rect.
    pub fn translate(&mut self, dx: f32, dy: f32, min_x: f32, min_y: f32, max_x: f32, max_y: f32) {
        let (x0, y0, x1, y1) = self.bounds();
        let dx = clamp_delta(dx, x0, x1, min_x, max_x);
        let dy = clamp_delta(dy, y0, y1, min_y, max_y);
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        match self {
            Mark::Freehand { points, .. } => {
                for point in points {
                    point.0 += dx;
                    point.1 += dy;
                }
            }
            Mark::Box { x0, y0, x1, y1, .. } | Mark::Ellipse { x0, y0, x1, y1, .. } => {
                *x0 += dx;
                *y0 += dy;
                *x1 += dx;
                *y1 += dy;
            }
        }
    }

    /// True when `(x, y)` lands on the stroke, fill, or the mark's grab area.
    pub fn hit_test(&self, x: f32, y: f32, slop: f32) -> bool {
        let slop = slop.max(0.0);
        match self {
            Mark::Freehand { points, style } => {
                let reach = style.thickness as f32 * 0.5 + slop;
                if points.is_empty() {
                    return false;
                }
                if points.len() == 1 {
                    return (x - points[0].0).hypot(y - points[0].1) <= reach;
                }
                if points
                    .windows(2)
                    .any(|pair| dist_to_segment(x, y, pair[0], pair[1]) <= reach)
                {
                    return true;
                }
                let (x0, y0, x1, y1) = point_bounds(points);
                x >= x0 - slop && x <= x1 + slop && y >= y0 - slop && y <= y1 + slop
            }
            Mark::Ellipse {
                x0,
                y0,
                x1,
                y1,
                style,
            } => ellipse_hit(x, y, *x0, *y0, *x1, *y1, *style, slop),
            Mark::Box {
                x0,
                y0,
                x1,
                y1,
                style,
            } => {
                let left = x0.min(*x1) - slop;
                let right = x0.max(*x1) + slop;
                let top = y0.min(*y1) - slop;
                let bottom = y0.max(*y1) + slop;
                if x < left || x > right || y < top || y > bottom {
                    return false;
                }
                if style.fill {
                    return true;
                }
                let reach = style.thickness as f32 * 0.5 + slop;
                let edge =
                    rect_edge_distance(x, y, x0.min(*x1), y0.min(*y1), x0.max(*x1), y0.max(*y1));
                edge <= reach
                    || (x >= x0.min(*x1)
                        && x <= x0.max(*x1)
                        && y >= y0.min(*y1)
                        && y <= y0.max(*y1))
            }
        }
    }

    /// Fit the mark into `next` bounds. A box takes those corners; a circle
    /// stroke scales from its current bounds into the new rectangle.
    pub fn set_bounds(&mut self, next: (f32, f32, f32, f32)) {
        let (nx0, ny0, nx1, ny1) = ordered_bounds(next);
        match self {
            Mark::Box { x0, y0, x1, y1, .. } | Mark::Ellipse { x0, y0, x1, y1, .. } => {
                *x0 = nx0;
                *y0 = ny0;
                *x1 = nx1;
                *y1 = ny1;
            }
            Mark::Freehand { points, .. } => {
                let current = point_bounds(points);
                for point in points.iter_mut() {
                    point.0 = map_range(point.0, current.0, current.2, nx0, nx1);
                    point.1 = map_range(point.1, current.1, current.3, ny0, ny1);
                }
            }
        }
    }
}

/// Topmost mark under `(x, y)`, searching from the last drawn mark.
pub fn hit_mark(marks: &[Mark], x: f32, y: f32, slop: f32) -> Option<usize> {
    marks
        .iter()
        .enumerate()
        .rev()
        .find(|(_, mark)| mark.hit_test(x, y, slop))
        .map(|(index, _)| index)
}

/// Resize `start` bounds by dragging `handle` to `cur`, clamped to the rect.
pub fn resize_bounds(
    start: (f32, f32, f32, f32),
    handle: CropHandle,
    cur: (f32, f32),
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    min_size: f32,
    square: bool,
) -> (f32, f32, f32, f32) {
    let (mut x0, mut y0, mut x1, mut y1) = ordered_bounds(start);
    let min_size = min_size.max(1.0);
    let max_x = max_x.max(min_x + min_size);
    let max_y = max_y.max(min_y + min_size);
    let px = cur.0.clamp(min_x, max_x);
    let py = cur.1.clamp(min_y, max_y);

    if matches!(handle, CropHandle::E | CropHandle::NE | CropHandle::SE) {
        x1 = px.max(x0 + min_size).min(max_x);
    }
    if matches!(handle, CropHandle::W | CropHandle::NW | CropHandle::SW) {
        x0 = px.min(x1 - min_size).max(min_x);
    }
    if matches!(handle, CropHandle::S | CropHandle::SE | CropHandle::SW) {
        y1 = py.max(y0 + min_size).min(max_y);
    }
    if matches!(handle, CropHandle::N | CropHandle::NE | CropHandle::NW) {
        y0 = py.min(y1 - min_size).max(min_y);
    }

    if square {
        let side = (x1 - x0).max(y1 - y0).max(min_size);
        match handle {
            CropHandle::NW => {
                x0 = (x1 - side).max(min_x);
                y0 = (y1 - side).max(min_y);
                x1 = x0 + side;
                y1 = y0 + side;
            }
            CropHandle::NE => {
                x1 = (x0 + side).min(max_x);
                y0 = (y1 - side).max(min_y);
                x0 = x1 - side;
                y1 = y0 + side;
            }
            CropHandle::SE => {
                x1 = (x0 + side).min(max_x);
                y1 = (y0 + side).min(max_y);
                x0 = x1 - side;
                y0 = y1 - side;
            }
            CropHandle::SW => {
                x0 = (x1 - side).max(min_x);
                y1 = (y0 + side).min(max_y);
                x1 = x0 + side;
                y0 = y1 - side;
            }
            CropHandle::E | CropHandle::W => {
                let cy = (start.1 + start.3) * 0.5;
                y0 = (cy - side * 0.5).max(min_y);
                y1 = (y0 + side).min(max_y);
                y0 = y1 - side;
            }
            CropHandle::N | CropHandle::S => {
                let cx = (start.0 + start.2) * 0.5;
                x0 = (cx - side * 0.5).max(min_x);
                x1 = (x0 + side).min(max_x);
                x0 = x1 - side;
            }
        }
    }

    ordered_bounds((
        x0.clamp(min_x, max_x),
        y0.clamp(min_y, max_y),
        x1.clamp(min_x, max_x),
        y1.clamp(min_y, max_y),
    ))
}

fn point_bounds(points: &[(f32, f32)]) -> (f32, f32, f32, f32) {
    if points.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for &(x, y) in points {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    (min_x, min_y, max_x, max_y)
}

fn ordered_bounds(bounds: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    (
        bounds.0.min(bounds.2),
        bounds.1.min(bounds.3),
        bounds.0.max(bounds.2),
        bounds.1.max(bounds.3),
    )
}

fn clamp_delta(delta: f32, start: f32, end: f32, min: f32, max: f32) -> f32 {
    let mut delta = delta;
    if start + delta < min {
        delta = min - start;
    }
    if end + delta > max {
        delta = max - end;
    }
    if start + delta < min {
        delta = min - start;
    }
    delta
}

fn map_range(value: f32, from0: f32, from1: f32, to0: f32, to1: f32) -> f32 {
    let span = from1 - from0;
    if span.abs() < 0.5 {
        (to0 + to1) * 0.5
    } else {
        to0 + (value - from0) / span * (to1 - to0)
    }
}

/// Keep the dragged corner on a square whose side is the larger axis delta.
pub fn square_end(anchor: (f32, f32), cur: (f32, f32)) -> (f32, f32) {
    let dx = cur.0 - anchor.0;
    let dy = cur.1 - anchor.1;
    let side = dx.abs().max(dy.abs());
    let sx = if dx < 0.0 { -1.0 } else { 1.0 };
    let sy = if dy < 0.0 { -1.0 } else { 1.0 };
    (anchor.0 + side * sx, anchor.1 + side * sy)
}

pub fn box_is_large_enough(x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
    (x1 - x0).abs() >= 3.0 && (y1 - y0).abs() >= 3.0
}

pub fn freehand_is_large_enough(points: &[(f32, f32)]) -> bool {
    points.len() >= 2 && path_length(points) >= 4.0
}

pub fn path_length(points: &[(f32, f32)]) -> f32 {
    points
        .windows(2)
        .map(|pair| {
            let dx = pair[1].0 - pair[0].0;
            let dy = pair[1].1 - pair[0].1;
            dx.hypot(dy)
        })
        .sum()
}

/// Append `point` when it has moved far enough from the last sample.
pub fn push_freehand_point(points: &mut Vec<(f32, f32)>, point: (f32, f32), min_step: f32) {
    if let Some(&(lx, ly)) = points.last() {
        let dx = point.0 - lx;
        let dy = point.1 - ly;
        if dx.hypot(dy) < min_step {
            return;
        }
    }
    points.push(point);
}

/// Map a master-pixel point into the cropped, resized output.
pub fn map_point(x: f32, y: f32, crop: CropRect, out_w: u32, out_h: u32) -> (f32, f32) {
    let cw = crop.w.max(1) as f32;
    let ch = crop.h.max(1) as f32;
    (
        (x - crop.x as f32) * out_w.max(1) as f32 / cw,
        (y - crop.y as f32) * out_h.max(1) as f32 / ch,
    )
}

pub fn thickness_scale(crop: CropRect, out_w: u32, out_h: u32) -> f32 {
    let sx = out_w.max(1) as f32 / crop.w.max(1) as f32;
    let sy = out_h.max(1) as f32 / crop.h.max(1) as f32;
    ((sx + sy) * 0.5).max(0.001)
}

/// Paint every mark onto `img`, which must already be the cropped output size.
pub fn apply(img: &mut RgbaImage, marks: &[Mark], crop: CropRect, out_w: u32, out_h: u32) {
    if img.width() == 0 || img.height() == 0 || marks.is_empty() {
        return;
    }
    let scale = thickness_scale(crop, out_w, out_h);
    for mark in marks {
        paint_mark(img, mark, crop, out_w, out_h, scale);
    }
}

fn paint_mark(
    img: &mut RgbaImage,
    mark: &Mark,
    crop: CropRect,
    out_w: u32,
    out_h: u32,
    scale: f32,
) {
    match mark {
        Mark::Freehand { points, style } => {
            let mapped: Vec<(f32, f32)> = points
                .iter()
                .map(|&(x, y)| map_point(x, y, crop, out_w, out_h))
                .collect();
            let thickness = (style.thickness as f32 * scale).max(1.0);
            let style = style.clamped();
            if style.fill {
                fill_polygon(img, &mapped, style);
            }
            stroke_polyline(img, &mapped, thickness, style);
        }
        Mark::Ellipse {
            x0,
            y0,
            x1,
            y1,
            style,
        } => {
            let (ax, ay) = map_point(*x0, *y0, crop, out_w, out_h);
            let (bx, by) = map_point(*x1, *y1, crop, out_w, out_h);
            let thickness = (style.thickness as f32 * scale).max(1.0);
            paint_ellipse(img, ax, ay, bx, by, thickness, style.clamped());
        }
        Mark::Box {
            x0,
            y0,
            x1,
            y1,
            style,
        } => {
            let (ax, ay) = map_point(*x0, *y0, crop, out_w, out_h);
            let (bx, by) = map_point(*x1, *y1, crop, out_w, out_h);
            let thickness = (style.thickness as f32 * scale).max(1.0);
            paint_box(img, ax, ay, bx, by, thickness, style.clamped());
        }
    }
}

fn paint_box(
    img: &mut RgbaImage,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    thickness: f32,
    style: MarkStyle,
) {
    let left = x0.min(x1);
    let right = x0.max(x1);
    let top = y0.min(y1);
    let bottom = y0.max(y1);
    if style.fill {
        fill_rect(img, left, top, right, bottom, style);
    }
    stroke_rect(img, left, top, right, bottom, thickness, style);
}

fn paint_ellipse(
    img: &mut RgbaImage,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    thickness: f32,
    style: MarkStyle,
) {
    let left = x0.min(x1);
    let right = x0.max(x1);
    let top = y0.min(y1);
    let bottom = y0.max(y1);
    if style.fill {
        fill_ellipse(img, left, top, right, bottom, style);
    }
    stroke_ellipse(img, left, top, right, bottom, thickness, style);
}

fn ellipse_geom(left: f32, top: f32, right: f32, bottom: f32) -> (f32, f32, f32, f32) {
    let cx = (left + right) * 0.5;
    let cy = (top + bottom) * 0.5;
    let rx = ((right - left) * 0.5).max(0.5);
    let ry = ((bottom - top) * 0.5).max(0.5);
    (cx, cy, rx, ry)
}

fn ellipse_norm(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    ((px - cx) / rx).hypot((py - cy) / ry)
}

fn ellipse_edge_distance(px: f32, py: f32, left: f32, top: f32, right: f32, bottom: f32) -> f32 {
    let (cx, cy, rx, ry) = ellipse_geom(left, top, right, bottom);
    let norm = ellipse_norm(px, py, cx, cy, rx, ry);
    (norm - 1.0).abs() * (rx * ry).sqrt()
}

fn ellipse_hit(
    x: f32,
    y: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    style: MarkStyle,
    slop: f32,
) -> bool {
    let left = x0.min(x1);
    let right = x0.max(x1);
    let top = y0.min(y1);
    let bottom = y0.max(y1);
    if x < left - slop || x > right + slop || y < top - slop || y > bottom + slop {
        return false;
    }
    let (cx, cy, rx, ry) = ellipse_geom(left, top, right, bottom);
    let norm = ellipse_norm(x, y, cx, cy, rx, ry);
    if style.fill && norm <= 1.0 {
        return true;
    }
    let reach = style.thickness as f32 * 0.5 + slop;
    ellipse_edge_distance(x, y, left, top, right, bottom) <= reach
        || (x >= left && x <= right && y >= top && y <= bottom)
}

fn stroke_ellipse(
    img: &mut RgbaImage,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    thickness: f32,
    style: MarkStyle,
) {
    let radius = thickness * 0.5;
    let pad = radius + 1.5;
    let Some((x0, y0, x1, y1)) = clip_bounds(img, left - pad, top - pad, right + pad, bottom + pad)
    else {
        return;
    };
    let bw = (x1 - x0) as usize;
    let bh = (y1 - y0) as usize;
    let mut coverage = vec![0.0f32; bw * bh];
    for y in y0..y1 {
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dist = ellipse_edge_distance(px, py, left, top, right, bottom);
            let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
            coverage[(y - y0) as usize * bw + (x - x0) as usize] = cov;
        }
    }
    blend_coverage(
        img,
        &coverage,
        bw,
        x0,
        y0,
        x1,
        y1,
        style.color,
        style.stroke_alpha(),
    );
}

fn fill_ellipse(
    img: &mut RgbaImage,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    style: MarkStyle,
) {
    let Some((x0, y0, x1, y1)) = clip_bounds(img, left - 1.0, top - 1.0, right + 1.0, bottom + 1.0)
    else {
        return;
    };
    let bw = (x1 - x0) as usize;
    let bh = (y1 - y0) as usize;
    let mut coverage = vec![0.0f32; bw * bh];
    let (cx, cy, rx, ry) = ellipse_geom(left, top, right, bottom);
    let scale = (rx * ry).sqrt();
    for y in y0..y1 {
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let norm = ellipse_norm(px, py, cx, cy, rx, ry);
            let cov = ((1.0 - norm) * scale + 0.5).clamp(0.0, 1.0);
            coverage[(y - y0) as usize * bw + (x - x0) as usize] = cov;
        }
    }
    blend_coverage(
        img,
        &coverage,
        bw,
        x0,
        y0,
        x1,
        y1,
        style.color,
        style.fill_alpha(),
    );
}

fn fill_polygon(img: &mut RgbaImage, points: &[(f32, f32)], style: MarkStyle) {
    if points.len() < 3 {
        return;
    }
    let (min_x, min_y, max_x, max_y) = bounds(points, 1.5);
    let Some((x0, y0, x1, y1)) = clip_bounds(img, min_x, min_y, max_x, max_y) else {
        return;
    };
    let bw = (x1 - x0) as usize;
    let bh = (y1 - y0) as usize;
    let mut coverage = vec![0.0f32; bw * bh];
    for y in y0..y1 {
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            if point_in_polygon(px, py, points) {
                coverage[(y - y0) as usize * bw + (x - x0) as usize] = 1.0;
            }
        }
    }
    blend_coverage(
        img,
        &coverage,
        bw,
        x0,
        y0,
        x1,
        y1,
        style.color,
        style.fill_alpha(),
    );
}

fn point_in_polygon(px: f32, py: f32, points: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = points.len() - 1;
    for i in 0..points.len() {
        let (xi, yi) = points[i];
        let (xj, yj) = points[j];
        let crosses = (yi > py) != (yj > py);
        if crosses {
            let denom = yj - yi;
            if denom.abs() > f32::EPSILON {
                let at_x = (xj - xi) * (py - yi) / denom + xi;
                if px < at_x {
                    inside = !inside;
                }
            }
        }
        j = i;
    }
    inside
}

fn stroke_polyline(img: &mut RgbaImage, points: &[(f32, f32)], thickness: f32, style: MarkStyle) {
    if points.is_empty() {
        return;
    }
    let radius = thickness * 0.5;
    let pad = radius + 1.5;
    let (min_x, min_y, max_x, max_y) = bounds(points, pad);
    let Some((x0, y0, x1, y1)) = clip_bounds(img, min_x, min_y, max_x, max_y) else {
        return;
    };
    let bw = (x1 - x0) as usize;
    let bh = (y1 - y0) as usize;
    let mut coverage = vec![0.0f32; bw * bh];
    if points.len() == 1 {
        stamp_disk(&mut coverage, bw, x0, y0, points[0].0, points[0].1, radius);
    } else {
        for pair in points.windows(2) {
            stamp_segment(&mut coverage, bw, x0, y0, x1, y1, pair[0], pair[1], radius);
        }
    }
    blend_coverage(
        img,
        &coverage,
        bw,
        x0,
        y0,
        x1,
        y1,
        style.color,
        style.stroke_alpha(),
    );
}

fn stroke_rect(
    img: &mut RgbaImage,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    thickness: f32,
    style: MarkStyle,
) {
    let radius = thickness * 0.5;
    let pad = radius + 1.5;
    let Some((x0, y0, x1, y1)) = clip_bounds(img, left - pad, top - pad, right + pad, bottom + pad)
    else {
        return;
    };
    let bw = (x1 - x0) as usize;
    let bh = (y1 - y0) as usize;
    let mut coverage = vec![0.0f32; bw * bh];
    for y in y0..y1 {
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dist = rect_edge_distance(px, py, left, top, right, bottom);
            let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
            coverage[(y - y0) as usize * bw + (x - x0) as usize] = cov;
        }
    }
    blend_coverage(
        img,
        &coverage,
        bw,
        x0,
        y0,
        x1,
        y1,
        style.color,
        style.stroke_alpha(),
    );
}

fn fill_rect(img: &mut RgbaImage, left: f32, top: f32, right: f32, bottom: f32, style: MarkStyle) {
    let Some((x0, y0, x1, y1)) = clip_bounds(img, left - 1.0, top - 1.0, right + 1.0, bottom + 1.0)
    else {
        return;
    };
    let bw = (x1 - x0) as usize;
    let bh = (y1 - y0) as usize;
    let mut coverage = vec![0.0f32; bw * bh];
    for y in y0..y1 {
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let cov = rect_fill_coverage(px, py, left, top, right, bottom);
            coverage[(y - y0) as usize * bw + (x - x0) as usize] = cov;
        }
    }
    blend_coverage(
        img,
        &coverage,
        bw,
        x0,
        y0,
        x1,
        y1,
        style.color,
        style.fill_alpha(),
    );
}

fn stamp_disk(
    coverage: &mut [f32],
    bw: usize,
    origin_x: u32,
    origin_y: u32,
    cx: f32,
    cy: f32,
    radius: f32,
) {
    let bh = coverage.len() / bw.max(1);
    let x1 = origin_x + bw as u32;
    let y1 = origin_y + bh as u32;
    let min_x = ((cx - radius - 1.0).floor() as i32).max(origin_x as i32) as u32;
    let min_y = ((cy - radius - 1.0).floor() as i32).max(origin_y as i32) as u32;
    let max_x = ((cx + radius + 1.0).ceil() as i32).min(x1 as i32).max(0) as u32;
    let max_y = ((cy + radius + 1.0).ceil() as i32).min(y1 as i32).max(0) as u32;
    for y in min_y..max_y {
        for x in min_x..max_x {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dist = (px - cx).hypot(py - cy);
            let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
            let idx = (y - origin_y) as usize * bw + (x - origin_x) as usize;
            coverage[idx] = coverage[idx].max(cov);
        }
    }
}

fn stamp_segment(
    coverage: &mut [f32],
    bw: usize,
    origin_x: u32,
    origin_y: u32,
    limit_x: u32,
    limit_y: u32,
    a: (f32, f32),
    b: (f32, f32),
    radius: f32,
) {
    let min_x = ((a.0.min(b.0) - radius - 1.0).floor() as i32)
        .max(origin_x as i32)
        .max(0) as u32;
    let min_y = ((a.1.min(b.1) - radius - 1.0).floor() as i32)
        .max(origin_y as i32)
        .max(0) as u32;
    let max_x = ((a.0.max(b.0) + radius + 1.0).ceil() as i32)
        .min(limit_x as i32)
        .max(0) as u32;
    let max_y = ((a.1.max(b.1) + radius + 1.0).ceil() as i32)
        .min(limit_y as i32)
        .max(0) as u32;
    for y in min_y..max_y {
        for x in min_x..max_x {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dist = dist_to_segment(px, py, a, b);
            let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
            let idx = (y - origin_y) as usize * bw + (x - origin_x) as usize;
            coverage[idx] = coverage[idx].max(cov);
        }
    }
}

fn dist_to_segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let vx = b.0 - a.0;
    let vy = b.1 - a.1;
    let len2 = vx * vx + vy * vy;
    if len2 <= 1e-6 {
        return (px - a.0).hypot(py - a.1);
    }
    let t = ((px - a.0) * vx + (py - a.1) * vy) / len2;
    let t = t.clamp(0.0, 1.0);
    let qx = a.0 + vx * t;
    let qy = a.1 + vy * t;
    (px - qx).hypot(py - qy)
}

fn rect_edge_distance(px: f32, py: f32, left: f32, top: f32, right: f32, bottom: f32) -> f32 {
    let inside = px >= left && px <= right && py >= top && py <= bottom;
    if inside {
        (px - left).min(right - px).min(py - top).min(bottom - py)
    } else {
        let dx = if px < left {
            left - px
        } else if px > right {
            px - right
        } else {
            0.0
        };
        let dy = if py < top {
            top - py
        } else if py > bottom {
            py - bottom
        } else {
            0.0
        };
        dx.hypot(dy)
    }
}

fn rect_fill_coverage(px: f32, py: f32, left: f32, top: f32, right: f32, bottom: f32) -> f32 {
    let dx = if px < left {
        left - px
    } else if px > right {
        px - right
    } else {
        0.0
    };
    let dy = if py < top {
        top - py
    } else if py > bottom {
        py - bottom
    } else {
        0.0
    };
    if dx == 0.0 && dy == 0.0 {
        let edge = (px - left).min(right - px).min(py - top).min(bottom - py);
        (edge + 0.5).clamp(0.0, 1.0)
    } else {
        (0.5 - dx.hypot(dy)).clamp(0.0, 1.0)
    }
}

fn bounds(points: &[(f32, f32)], pad: f32) -> (f32, f32, f32, f32) {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for &(x, y) in points {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    (min_x - pad, min_y - pad, max_x + pad, max_y + pad)
}

fn clip_bounds(
    img: &RgbaImage,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> Option<(u32, u32, u32, u32)> {
    let x0 = min_x.floor().max(0.0) as u32;
    let y0 = min_y.floor().max(0.0) as u32;
    let x1 = max_x.ceil().min(img.width() as f32).max(0.0) as u32;
    let y1 = max_y.ceil().min(img.height() as f32).max(0.0) as u32;
    if x0 >= x1 || y0 >= y1 || x0 >= img.width() || y0 >= img.height() {
        None
    } else {
        Some((x0, y0, x1.min(img.width()), y1.min(img.height())))
    }
}

fn blend_coverage(
    img: &mut RgbaImage,
    coverage: &[f32],
    bw: usize,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    color: Rgb,
    alpha: f32,
) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    for y in y0..y1 {
        for x in x0..x1 {
            let cov = coverage[(y - y0) as usize * bw + (x - x0) as usize];
            if cov <= 0.0 {
                continue;
            }
            blend_at(img, x, y, color, cov * alpha);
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

    fn white(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]))
    }

    fn full(w: u32, h: u32) -> CropRect {
        CropRect::full(w, h)
    }

    #[test]
    fn set_thickness_updates_an_existing_mark() {
        let mut mark = Mark::Box {
            x0: 4.0,
            y0: 6.0,
            x1: 40.0,
            y1: 28.0,
            style: MarkStyle::default(),
        };
        mark.set_thickness(12);
        assert_eq!(mark.style().thickness, 12);
        mark.set_thickness(99);
        assert_eq!(mark.style().thickness, MAX_THICKNESS);
    }

    #[test]
    fn set_color_updates_an_existing_mark() {
        let mut mark = Mark::Freehand {
            points: vec![(4.0, 4.0), (20.0, 8.0)],
            style: MarkStyle::default(),
        };
        mark.set_color([92, 200, 245]);
        assert_eq!(mark.style().color, [92, 200, 245]);
    }

    #[test]
    fn translate_moves_a_mark_and_stops_at_the_crop() {
        let mut mark = Mark::Box {
            x0: 10.0,
            y0: 12.0,
            x1: 30.0,
            y1: 28.0,
            style: MarkStyle::default(),
        };
        mark.translate(8.0, -4.0, 0.0, 0.0, 40.0, 40.0);
        assert_eq!(mark.bounds(), (18.0, 8.0, 38.0, 24.0));
        mark.translate(20.0, 30.0, 0.0, 0.0, 40.0, 40.0);
        assert_eq!(mark.bounds(), (20.0, 24.0, 40.0, 40.0));
    }

    #[test]
    fn hit_mark_prefers_the_topmost_highlight() {
        let marks = [
            Mark::Box {
                x0: 4.0,
                y0: 4.0,
                x1: 36.0,
                y1: 28.0,
                style: MarkStyle::default(),
            },
            Mark::Freehand {
                points: vec![(8.0, 16.0), (32.0, 16.0)],
                style: MarkStyle {
                    thickness: 6,
                    ..MarkStyle::default()
                },
            },
        ];
        assert_eq!(hit_mark(&marks, 20.0, 16.0, 2.0), Some(1));
        assert_eq!(hit_mark(&marks, 6.0, 6.0, 2.0), Some(0));
        assert_eq!(hit_mark(&marks, 70.0, 50.0, 2.0), None);
    }

    #[test]
    fn resize_scales_a_circle_stroke_into_the_new_bounds() {
        let mut mark = Mark::Freehand {
            points: vec![(10.0, 10.0), (30.0, 10.0), (30.0, 20.0)],
            style: MarkStyle::default(),
        };
        let next = resize_bounds(
            mark.bounds(),
            CropHandle::SE,
            (50.0, 40.0),
            0.0,
            0.0,
            80.0,
            60.0,
            MIN_MARK_SIZE,
            false,
        );
        mark.set_bounds(next);
        let (x0, y0, x1, y1) = mark.bounds();
        assert!((x0 - 10.0).abs() < 0.01);
        assert!((y0 - 10.0).abs() < 0.01);
        assert!((x1 - 50.0).abs() < 0.01);
        assert!((y1 - 40.0).abs() < 0.01);
    }

    #[test]
    fn resize_keeps_a_box_inside_the_crop() {
        let next = resize_bounds(
            (10.0, 10.0, 30.0, 24.0),
            CropHandle::NW,
            (-8.0, -4.0),
            0.0,
            0.0,
            40.0,
            40.0,
            MIN_MARK_SIZE,
            false,
        );
        assert_eq!(next, (0.0, 0.0, 30.0, 24.0));
    }

    #[test]
    fn square_end_matches_the_longer_side() {
        let end = square_end((10.0, 10.0), (40.0, 22.0));
        assert!((end.0 - 40.0).abs() < 0.01);
        assert!((end.1 - 40.0).abs() < 0.01);
        let end = square_end((50.0, 50.0), (20.0, 35.0));
        assert!((end.0 - 20.0).abs() < 0.01);
        assert!((end.1 - 20.0).abs() < 0.01);
    }

    #[test]
    fn map_point_follows_crop_and_output_size() {
        let crop = CropRect {
            x: 100,
            y: 50,
            w: 200,
            h: 100,
        };
        let (x, y) = map_point(200.0, 100.0, crop, 100, 50);
        assert!((x - 50.0).abs() < 0.01);
        assert!((y - 25.0).abs() < 0.01);
        assert!((thickness_scale(crop, 100, 50) - 0.5).abs() < 0.01);
    }

    #[test]
    fn freehand_stroke_paints_the_mark_colour() {
        let mut img = white(80, 60);
        let mark = Mark::Freehand {
            points: vec![(10.0, 30.0), (70.0, 30.0)],
            style: MarkStyle {
                color: [240, 40, 40],
                thickness: 6,
                opacity: 100,
                fill: false,
            },
        };
        apply(&mut img, &[mark], full(80, 60), 80, 60);
        let mid = img.get_pixel(40, 30);
        assert!(
            mid[0] > 200 && mid[1] < 80 && mid[2] < 80,
            "expected a red stroke, got {mid:?}"
        );
        let away = img.get_pixel(40, 8);
        assert_eq!(*away, Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn box_outline_leaves_the_centre_and_paints_the_edge() {
        let mut img = white(80, 60);
        let mark = Mark::Box {
            x0: 16.0,
            y0: 12.0,
            x1: 64.0,
            y1: 48.0,
            style: MarkStyle {
                color: [20, 80, 220],
                thickness: 4,
                opacity: 100,
                fill: false,
            },
        };
        apply(&mut img, &[mark], full(80, 60), 80, 60);
        let edge = img.get_pixel(16, 30);
        assert!(
            edge[2] > 160 && edge[0] < 80,
            "expected a blue edge, got {edge:?}"
        );
        let centre = img.get_pixel(40, 30);
        assert_eq!(*centre, Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn filled_box_tints_the_centre_without_hiding_it() {
        let mut img = white(80, 60);
        let mark = Mark::Box {
            x0: 16.0,
            y0: 12.0,
            x1: 64.0,
            y1: 48.0,
            style: MarkStyle {
                color: [20, 80, 220],
                thickness: 4,
                opacity: 100,
                fill: true,
            },
        };
        apply(&mut img, &[mark], full(80, 60), 80, 60);
        let centre = img.get_pixel(40, 30);
        assert!(
            centre[2] > centre[0] && centre[0] > 80,
            "fill should tint, not replace, the centre: {centre:?}"
        );
    }

    #[test]
    fn crop_mapping_drops_marks_outside_the_kept_region() {
        let mut img = white(50, 40);
        let mark = Mark::Freehand {
            points: vec![(4.0, 4.0), (20.0, 4.0)],
            style: MarkStyle {
                color: [240, 40, 40],
                thickness: 6,
                opacity: 100,
                fill: false,
            },
        };
        let crop = CropRect {
            x: 40,
            y: 20,
            w: 50,
            h: 40,
        };
        apply(&mut img, &[mark], crop, 50, 40);
        assert_eq!(*img.get_pixel(10, 4), Rgba([255, 255, 255, 255]));
        assert_eq!(*img.get_pixel(25, 20), Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn partial_opacity_blends_with_the_screenshot() {
        let mut img = white(40, 40);
        let mark = Mark::Freehand {
            points: vec![(8.0, 20.0), (32.0, 20.0)],
            style: MarkStyle {
                color: [0, 0, 0],
                thickness: 8,
                opacity: 50,
                fill: false,
            },
        };
        apply(&mut img, &[mark], full(40, 40), 40, 40);
        let mid = img.get_pixel(20, 20);
        assert!(
            mid[0] > 80 && mid[0] < 180,
            "50% black on white should land near mid grey, got {mid:?}"
        );
    }

    #[test]
    fn ellipse_outline_leaves_the_centre_and_paints_the_edge() {
        let mut img = white(80, 60);
        let mark = Mark::Ellipse {
            x0: 16.0,
            y0: 12.0,
            x1: 64.0,
            y1: 48.0,
            style: MarkStyle {
                color: [20, 80, 220],
                thickness: 4,
                opacity: 100,
                fill: false,
            },
        };
        apply(&mut img, &[mark], full(80, 60), 80, 60);
        let edge = img.get_pixel(16, 30);
        assert!(
            edge[2] > 160 && edge[0] < 80,
            "expected a blue ellipse edge, got {edge:?}"
        );
        let centre = img.get_pixel(40, 30);
        assert_eq!(*centre, Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn filled_ellipse_tints_the_centre_without_hiding_it() {
        let mut img = white(80, 60);
        let mark = Mark::Ellipse {
            x0: 16.0,
            y0: 12.0,
            x1: 64.0,
            y1: 48.0,
            style: MarkStyle {
                color: [20, 80, 220],
                thickness: 4,
                opacity: 100,
                fill: true,
            },
        };
        apply(&mut img, &[mark], full(80, 60), 80, 60);
        let centre = img.get_pixel(40, 30);
        assert!(
            centre[2] > centre[0] && centre[0] > 80,
            "fill should tint, not replace, the centre: {centre:?}"
        );
    }

    #[test]
    fn filled_freehand_loop_tints_the_inside() {
        let mut img = white(60, 60);
        let mark = Mark::Freehand {
            points: vec![
                (12.0, 12.0),
                (48.0, 12.0),
                (48.0, 48.0),
                (12.0, 48.0),
                (12.0, 12.0),
            ],
            style: MarkStyle {
                color: [20, 80, 220],
                thickness: 3,
                opacity: 100,
                fill: true,
            },
        };
        apply(&mut img, &[mark], full(60, 60), 60, 60);
        let centre = img.get_pixel(30, 30);
        assert!(
            centre[2] > centre[0] && centre[0] > 80,
            "filled loop should tint the inside: {centre:?}"
        );
    }
}
