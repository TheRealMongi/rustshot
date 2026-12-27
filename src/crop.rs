//! Non-destructive crop geometry for the preview editor.
//!
//! Crop coordinates are integer pixels in the native-resolution master
//! capture. The preview draws the full master with a crop overlay and only
//! renders the selected region for export.

use egui::{Pos2, Rect};

use crate::overlay::AspectLock;

pub const MIN_CROP: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl CropRect {
    pub fn full(w: u32, h: u32) -> Self {
        Self { x: 0, y: 0, w, h }
    }

    pub fn right(&self) -> u32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> u32 {
        self.y + self.h
    }

    pub fn is_full(&self, master_w: u32, master_h: u32) -> bool {
        self.x == 0 && self.y == 0 && self.w == master_w && self.h == master_h
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CropHandle {
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
}

impl CropHandle {
    pub fn is_corner(self) -> bool {
        matches!(
            self,
            CropHandle::NE | CropHandle::NW | CropHandle::SE | CropHandle::SW
        )
    }
}

pub fn clamp_crop(rect: CropRect, master_w: u32, master_h: u32) -> CropRect {
    let mw = master_w.max(1);
    let mh = master_h.max(1);
    let w = rect.w.clamp(1, mw);
    let h = rect.h.clamp(1, mh);
    let x = rect.x.min(mw - w);
    let y = rect.y.min(mh - h);
    CropRect { x, y, w, h }
}

fn rect_from_f32(x0: f32, y0: f32, x1: f32, y1: f32, mw: u32, mh: u32) -> CropRect {
    let mw = mw.max(1) as f32;
    let mh = mh.max(1) as f32;
    let ax = x0.min(x1).clamp(0.0, mw - 1.0);
    let ay = y0.min(y1).clamp(0.0, mh - 1.0);
    let bx = x0.max(x1).clamp(ax + 1.0, mw);
    let by = y0.max(y1).clamp(ay + 1.0, mh);
    let x = ax.round() as u32;
    let y = ay.round() as u32;
    let right = (bx.round() as u32).min(mw as u32).max(x + 1);
    let bottom = (by.round() as u32).min(mh as u32).max(y + 1);
    CropRect {
        x,
        y,
        w: right - x,
        h: bottom - y,
    }
}

pub fn crop_screen_rect(fit: Rect, master_w: u32, master_h: u32, crop: CropRect) -> Rect {
    let sx = fit.width() / master_w.max(1) as f32;
    let sy = fit.height() / master_h.max(1) as f32;
    Rect::from_min_max(
        Pos2::new(
            fit.min.x + crop.x as f32 * sx,
            fit.min.y + crop.y as f32 * sy,
        ),
        Pos2::new(
            fit.min.x + crop.right() as f32 * sx,
            fit.min.y + crop.bottom() as f32 * sy,
        ),
    )
}

pub fn view_to_master(fit: Rect, master_w: u32, master_h: u32, pos: Pos2) -> Pos2 {
    let mw = master_w.max(1) as f32;
    let mh = master_h.max(1) as f32;
    let x = ((pos.x - fit.min.x) / fit.width().max(0.001) * mw).clamp(0.0, mw);
    let y = ((pos.y - fit.min.y) / fit.height().max(0.001) * mh).clamp(0.0, mh);
    Pos2::new(x, y)
}

pub fn handle_points(
    fit: Rect,
    master_w: u32,
    master_h: u32,
    crop: CropRect,
) -> [(CropHandle, Pos2); 8] {
    let r = crop_screen_rect(fit, master_w, master_h, crop);
    let cx = r.center().x;
    let cy = r.center().y;
    [
        (CropHandle::NW, r.left_top()),
        (CropHandle::NE, r.right_top()),
        (CropHandle::SE, r.right_bottom()),
        (CropHandle::SW, r.left_bottom()),
        (CropHandle::N, Pos2::new(cx, r.min.y)),
        (CropHandle::S, Pos2::new(cx, r.max.y)),
        (CropHandle::W, Pos2::new(r.min.x, cy)),
        (CropHandle::E, Pos2::new(r.max.x, cy)),
    ]
}

pub fn hit_handle(
    pointer: Pos2,
    fit: Rect,
    master_w: u32,
    master_h: u32,
    crop: CropRect,
    radius: f32,
) -> Option<CropHandle> {
    let _ = fit;
    let mut best: Option<(CropHandle, f32)> = None;
    for (handle, pos) in handle_points(fit, master_w, master_h, crop) {
        let d = pointer.distance(pos);
        if d <= radius && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((handle, d));
        }
    }
    best.map(|(h, _)| h)
}

pub fn move_crop(
    start: CropRect,
    start_pointer: Pos2,
    cur_pointer: Pos2,
    master_w: u32,
    master_h: u32,
) -> CropRect {
    let dx = (cur_pointer.x - start_pointer.x).round() as i64;
    let dy = (cur_pointer.y - start_pointer.y).round() as i64;
    let mw = master_w.max(1) as i64;
    let mh = master_h.max(1) as i64;
    let x = (start.x as i64 + dx).clamp(0, (mw - start.w as i64).max(0)) as u32;
    let y = (start.y as i64 + dy).clamp(0, (mh - start.h as i64).max(0)) as u32;
    CropRect { x, y, ..start }
}

/// Freehand handle resize: opposite edges stay fixed.
pub fn resize_crop_free(
    start: CropRect,
    handle: CropHandle,
    cur: Pos2,
    master_w: u32,
    master_h: u32,
    min_size: u32,
) -> CropRect {
    let mw = master_w.max(1) as i64;
    let mh = master_h.max(1) as i64;
    let min = (min_size.max(1) as i64).min(mw.min(mh).max(1));
    let mut x0 = start.x as i64;
    let mut y0 = start.y as i64;
    let mut x1 = start.right() as i64;
    let mut y1 = start.bottom() as i64;
    let px = cur.x.round() as i64;
    let py = cur.y.round() as i64;

    if matches!(handle, CropHandle::E | CropHandle::NE | CropHandle::SE) {
        x1 = px.clamp(x0 + min, mw);
    }
    if matches!(handle, CropHandle::W | CropHandle::NW | CropHandle::SW) {
        x0 = px.clamp(0, x1 - min);
    }
    if matches!(handle, CropHandle::S | CropHandle::SE | CropHandle::SW) {
        y1 = py.clamp(y0 + min, mh);
    }
    if matches!(handle, CropHandle::N | CropHandle::NE | CropHandle::NW) {
        y0 = py.clamp(0, y1 - min);
    }
    CropRect {
        x: x0 as u32,
        y: y0 as u32,
        w: (x1 - x0) as u32,
        h: (y1 - y0) as u32,
    }
}

/// Aspect-locked handle resize. Corner drags keep the opposite corner fixed;
/// edge drags scale the other axis around the crop centre.
pub fn resize_crop_ratio(
    start: CropRect,
    handle: CropHandle,
    cur: Pos2,
    ratio: f32,
    master_w: u32,
    master_h: u32,
    min_size: u32,
) -> CropRect {
    let mw = master_w.max(1) as f32;
    let mh = master_h.max(1) as f32;
    let ratio = ratio.max(0.001);
    let min_w = (min_size.max(1) as f32 * ratio.max(1.0)).max(min_size.max(1) as f32);
    let s = start;
    let (wanted_w, allowed_w, fixed_x, fixed_y, dir_x, dir_y, centered) = match handle {
        CropHandle::NW | CropHandle::NE | CropHandle::SE | CropHandle::SW => {
            let (ax, ay, dx, dy) = match handle {
                CropHandle::NW => (s.right() as f32, s.bottom() as f32, -1.0, -1.0),
                CropHandle::NE => (s.x as f32, s.bottom() as f32, 1.0, -1.0),
                CropHandle::SE => (s.x as f32, s.y as f32, 1.0, 1.0),
                _ => (s.right() as f32, s.y as f32, -1.0, 1.0),
            };
            let dx_pointer = ((cur.x - ax) * dx).max(0.0);
            let dy_pointer = ((cur.y - ay) * dy).max(0.0);
            let max_w = if dx > 0.0 { mw - ax } else { ax };
            let max_h = if dy > 0.0 { mh - ay } else { ay };
            let wanted = dx_pointer.max(dy_pointer * ratio);
            (wanted, max_w.min(max_h * ratio), ax, ay, dx, dy, false)
        }
        CropHandle::E | CropHandle::W => {
            let dir_x = if handle == CropHandle::E { 1.0 } else { -1.0 };
            let ax = if handle == CropHandle::E {
                s.x as f32
            } else {
                s.right() as f32
            };
            let cy = s.y as f32 + s.h as f32 / 2.0;
            let wanted = ((cur.x - ax) * dir_x).max(0.0);
            let max_w = if dir_x > 0.0 { mw - ax } else { ax };
            let max_h = 2.0 * cy.min(mh - cy);
            (wanted, max_w.min(max_h * ratio), ax, cy, dir_x, 0.0, true)
        }
        CropHandle::N | CropHandle::S => {
            let dir_y = if handle == CropHandle::S { 1.0 } else { -1.0 };
            let ay = if handle == CropHandle::S {
                s.y as f32
            } else {
                s.bottom() as f32
            };
            let cx = s.x as f32 + s.w as f32 / 2.0;
            let wanted_h = ((cur.y - ay) * dir_y).max(0.0);
            let max_h = if dir_y > 0.0 { mh - ay } else { ay };
            let max_w = 2.0 * cx.min(mw - cx);
            (
                wanted_h * ratio,
                max_w.min(max_h * ratio),
                cx,
                ay,
                0.0,
                dir_y,
                true,
            )
        }
    };

    let allowed_w = allowed_w.max(1.0);
    let lo = min_w.min(allowed_w);
    let w = wanted_w.clamp(lo, allowed_w);
    let h = w / ratio;
    let (x0, y0, x1, y1) = if centered {
        if matches!(handle, CropHandle::E | CropHandle::W) {
            let cy = fixed_y;
            let y0 = cy - h / 2.0;
            if dir_x > 0.0 {
                (fixed_x, y0, fixed_x + w, y0 + h)
            } else {
                (fixed_x - w, y0, fixed_x, y0 + h)
            }
        } else {
            let cx = fixed_x;
            let x0 = cx - w / 2.0;
            if dir_y > 0.0 {
                (x0, fixed_y, x0 + w, fixed_y + h)
            } else {
                (x0, fixed_y - h, x0 + w, fixed_y)
            }
        }
    } else {
        let x0 = if dir_x > 0.0 { fixed_x } else { fixed_x - w };
        let y0 = if dir_y > 0.0 { fixed_y } else { fixed_y - h };
        (x0, y0, x0 + w, y0 + h)
    };
    clamp_crop(
        rect_from_f32(x0, y0, x1, y1, master_w, master_h),
        master_w,
        master_h,
    )
}

/// Draw a fresh crop selection from `anchor` to `cur` (freehand).
pub fn new_crop_free(
    anchor: Pos2,
    cur: Pos2,
    master_w: u32,
    master_h: u32,
    min_size: u32,
) -> CropRect {
    let mw = master_w.max(1) as f32;
    let mh = master_h.max(1) as f32;
    let ax = anchor.x.clamp(0.0, mw) as i64;
    let ay = anchor.y.clamp(0.0, mh) as i64;
    let px = cur.x.round().clamp(0.0, mw) as i64;
    let py = cur.y.round().clamp(0.0, mh) as i64;
    let min = min_size.max(1).min(master_w.max(1)).min(master_h.max(1)) as i64;
    let mut x0 = ax.min(px);
    let mut x1 = ax.max(px);
    let mut y0 = ay.min(py);
    let mut y1 = ay.max(py);
    if x1 - x0 < min {
        if px >= ax {
            x1 = (x0 + min).min(master_w as i64);
            x0 = (x1 - min).max(0);
        } else {
            x0 = (x1 - min).max(0);
            x1 = (x0 + min).min(master_w as i64);
        }
    }
    if y1 - y0 < min {
        if py >= ay {
            y1 = (y0 + min).min(master_h as i64);
            y0 = (y1 - min).max(0);
        } else {
            y0 = (y1 - min).max(0);
            y1 = (y0 + min).min(master_h as i64);
        }
    }
    CropRect {
        x: x0 as u32,
        y: y0 as u32,
        w: (x1 - x0).max(1) as u32,
        h: (y1 - y0).max(1) as u32,
    }
}

/// Draw a fresh crop selection from `anchor` to `cur` with an aspect lock.
pub fn new_crop_ratio(
    anchor: Pos2,
    cur: Pos2,
    ratio: f32,
    master_w: u32,
    master_h: u32,
    min_size: u32,
) -> CropRect {
    let mw = master_w.max(1) as f32;
    let mh = master_h.max(1) as f32;
    let ratio = ratio.max(0.001);
    let ax = anchor.x.clamp(0.0, mw);
    let ay = anchor.y.clamp(0.0, mh);
    let dx = cur.x - ax;
    let dy = cur.y - ay;
    let dir_x = if dx < 0.0 { -1.0 } else { 1.0 };
    let dir_y = if dy < 0.0 { -1.0 } else { 1.0 };
    let max_w = if dir_x > 0.0 { mw - ax } else { ax };
    let max_h = if dir_y > 0.0 { mh - ay } else { ay };
    let allowed_w = max_w.min(max_h * ratio).max(1.0);
    let min_w = (min_size.max(1) as f32 * ratio.max(1.0)).max(min_size.max(1) as f32);
    let wanted = dx.abs().max(dy.abs() * ratio);
    let w = wanted.clamp(min_w.min(allowed_w), allowed_w);
    let h = w / ratio;
    let x0 = if dir_x > 0.0 { ax } else { ax - w };
    let y0 = if dir_y > 0.0 { ay } else { ay - h };
    clamp_crop(
        rect_from_f32(x0, y0, x0 + w, y0 + h, master_w, master_h),
        master_w,
        master_h,
    )
}

/// Largest rectangle with `ratio` that fits inside `crop`, centred in it.
pub fn fit_crop_to_ratio(crop: CropRect, ratio: f32, master_w: u32, master_h: u32) -> CropRect {
    let ratio = ratio.max(0.001);
    let cw = crop.w.max(1) as f32;
    let ch = crop.h.max(1) as f32;
    let (w, h) = if cw / ch > ratio {
        (ch * ratio, ch)
    } else {
        (cw, cw / ratio)
    };
    let w = (w.round() as u32).clamp(1, master_w.max(1));
    let h = (h.round() as u32).clamp(1, master_h.max(1));
    let min_w = (MIN_CROP as f32 * ratio.max(1.0)).max(MIN_CROP as f32);
    let w = w
        .max((min_w.round() as u32).min(master_w.max(1)))
        .min(master_w.max(1));
    let h = h.max(MIN_CROP.min(master_h.max(1))).min(master_h.max(1));
    let x = crop.x + (crop.w.saturating_sub(w)) / 2;
    let y = crop.y + (crop.h.saturating_sub(h)) / 2;
    clamp_crop(CropRect { x, y, w, h }, master_w, master_h)
}

/// The crop overlay's aspect choice. `Free` is freehand.
pub type CropAspect = AspectLock;

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_ratio(r: CropRect, ratio: f32) -> bool {
        ((r.w as f32 / r.h as f32) / ratio - 1.0).abs() < 0.03
    }

    #[test]
    fn move_crop_stays_inside_master() {
        let start = CropRect {
            x: 100,
            y: 80,
            w: 400,
            h: 300,
        };
        let moved = move_crop(
            start,
            Pos2::new(500.0, 500.0),
            Pos2::new(5000.0, 5000.0),
            1920,
            1080,
        );
        assert_eq!(
            moved,
            CropRect {
                x: 1520,
                y: 780,
                w: 400,
                h: 300
            }
        );
        let moved_back = move_crop(
            start,
            Pos2::new(500.0, 500.0),
            Pos2::new(-900.0, -900.0),
            1920,
            1080,
        );
        assert_eq!(
            moved_back,
            CropRect {
                x: 0,
                y: 0,
                w: 400,
                h: 300
            }
        );
    }

    #[test]
    fn free_resize_keeps_opposite_edges() {
        let start = CropRect {
            x: 100,
            y: 100,
            w: 500,
            h: 400,
        };
        let r = resize_crop_free(
            start,
            CropHandle::SE,
            Pos2::new(700.0, 650.0),
            1920,
            1080,
            MIN_CROP,
        );
        assert_eq!(
            r,
            CropRect {
                x: 100,
                y: 100,
                w: 600,
                h: 550
            }
        );
        let r = resize_crop_free(
            start,
            CropHandle::NW,
            Pos2::new(50.0, 20.0),
            1920,
            1080,
            MIN_CROP,
        );
        assert_eq!(
            r,
            CropRect {
                x: 50,
                y: 20,
                w: 550,
                h: 480
            }
        );
    }

    #[test]
    fn ratio_resize_preserves_popular_ratios() {
        let start = CropRect {
            x: 300,
            y: 200,
            w: 600,
            h: 400,
        };
        let ratios = [
            AspectLock::R16x9.ratio().unwrap(),
            AspectLock::R9x16.ratio().unwrap(),
            AspectLock::R1x1.ratio().unwrap(),
            AspectLock::R4x3.ratio().unwrap(),
            AspectLock::R21x9.ratio().unwrap(),
        ];
        for ratio in ratios {
            for handle in [
                CropHandle::N,
                CropHandle::S,
                CropHandle::E,
                CropHandle::W,
                CropHandle::NE,
                CropHandle::NW,
                CropHandle::SE,
                CropHandle::SW,
            ] {
                let r = resize_crop_ratio(
                    start,
                    handle,
                    Pos2::new(760.0, 540.0),
                    ratio,
                    1920,
                    1080,
                    MIN_CROP,
                );
                assert!(r.w >= 1 && r.h >= 1);
                assert!(r.x + r.w <= 1920 && r.y + r.h <= 1080);
                assert!(
                    approx_ratio(r, ratio),
                    "handle {handle:?} ratio {ratio} got {r:?}"
                );
            }
        }
    }

    #[test]
    fn fit_ratio_centres_inside_selection() {
        let full = CropRect::full(1920, 1080);
        let square = fit_crop_to_ratio(full, 1.0, 1920, 1080);
        assert_eq!(square.w, square.h);
        assert_eq!(square.x + square.w / 2, 960);
        let tall = fit_crop_to_ratio(full, 9.0 / 16.0, 1920, 1080);
        assert!(approx_ratio(tall, 9.0 / 16.0));
        assert_eq!(tall.h, 1080);
        let wide = fit_crop_to_ratio(full, 21.0 / 9.0, 1920, 1080);
        assert!(approx_ratio(wide, 21.0 / 9.0));
        assert_eq!(wide.w, 1920);
    }

    #[test]
    fn new_crop_respects_ratio_and_bounds() {
        let anchor = Pos2::new(200.0, 200.0);
        let r = new_crop_ratio(
            anchor,
            Pos2::new(1000.0, 900.0),
            16.0 / 9.0,
            1920,
            1080,
            MIN_CROP,
        );
        assert!(approx_ratio(r, 16.0 / 9.0));
        assert!(r.x + r.w <= 1920 && r.y + r.h <= 1080);
        let tall = new_crop_ratio(
            Pos2::new(400.0, 100.0),
            Pos2::new(500.0, 1000.0),
            9.0 / 16.0,
            1920,
            1080,
            MIN_CROP,
        );
        assert!(approx_ratio(tall, 9.0 / 16.0));
        assert!(tall.x + tall.w <= 1920 && tall.y + tall.h <= 1080);
    }
}
