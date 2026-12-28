//! macOS screen and window capture through Core Graphics.
//!
//! Full-workspace capture uses `CGDisplayCreateImage` on each active display
//! and stitches the results into one canvas whose bounds match the global
//! coordinate space.
//!
//! Window capture uses `CGWindowListCreateImageFromArray`, which renders the
//! window's pixels even when it is covered by another window.
//!
//! Window listing uses `CGWindowListCopyWindowInfo` to enumerate on-screen,
//! non-desktop windows.
//!
//! Note: `CGWindowListCreateImage` / `CGWindowListCopyWindowInfo` are
//! deprecated in macOS 15 (Sequoia), but Apple has not yet provided a
//! synchronous single-frame alternative that works without the ScreenCaptureKit
//! permission workflow. These APIs remain functional on all macOS versions as
//! of late 2026.

#![cfg(target_os = "macos")]

use image::{Rgba, RgbaImage};

use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFRelease, CFTypeRef, TCFType};
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use core_graphics::display::{
    CGDirectDisplayID, CGDisplay, CGDisplayBounds, CGDisplayCreateImage, CGRect,
};
use core_graphics::image::CGImage;
use core_graphics::window::{
    kCGNullWindowID, kCGWindowImageBestResolution, kCGWindowImageDefault,
    kCGWindowListExcludeDesktopElements, kCGWindowListOptionIncludingWindow,
    kCGWindowListOptionOnScreenOnly, CGWindowListCopyWindowInfo, CGWindowListCreateImageFromArray,
};

use crate::windows::WindowChoice;

const HANDLE_PREFIX: &str = "macos:";

pub(crate) fn is_macos_handle(handle: &str) -> bool {
    handle.starts_with(HANDLE_PREFIX)
}

// ── Public entry points ──────────────────────────────────────────────────────

pub(crate) fn capture_workspace() -> Result<RgbaImage, String> {
    let displays = active_displays()?;
    if displays.is_empty() {
        return Err("No active displays found.".to_owned());
    }

    // Compute the bounding rectangle that contains all displays in global
    // (Core Graphics) coordinates.  CG coords have (0,0) at the bottom-left of
    // the primary display; Y increases upwards.
    let mut global_min_x = f64::MAX;
    let mut global_min_y = f64::MAX;
    let mut global_max_x = f64::MIN;
    let mut global_max_y = f64::MIN;
    for &display in &displays {
        let bounds = unsafe { CGDisplayBounds(display) };
        global_min_x = global_min_x.min(bounds.origin.x);
        global_min_y = global_min_y.min(bounds.origin.y);
        global_max_x = global_max_x.max(bounds.origin.x + bounds.size.width);
        global_max_y = global_max_y.max(bounds.origin.y + bounds.size.height);
    }
    let canvas_w = (global_max_x - global_min_x).round() as u32;
    let canvas_h = (global_max_y - global_min_y).round() as u32;
    if canvas_w == 0 || canvas_h == 0 {
        return Err("The display bounds have zero area.".to_owned());
    }

    let mut canvas = RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([0, 0, 0, 255]));

    for &display in &displays {
        let bounds = unsafe { CGDisplayBounds(display) };
        let cg_image = unsafe { CGDisplayCreateImage(display) };
        if cg_image.is_null() {
            // If a display fails, skip it rather than aborting entirely.
            continue;
        }
        let cg_image = unsafe { CGImage::from_ptr(cg_image) };
        let rgba = cgimage_to_rgba(&cg_image)?;

        // Translate CG (bottom-left origin) to image (top-left origin).
        // global_min_y is the minimum Y (bottom in CG coords → top in image).
        // A display's CG origin.y is its bottom edge.  Its top edge in image
        // coords is: canvas_h - (origin.y + height - global_min_y).
        let img_x = (bounds.origin.x - global_min_x).round() as i64;
        let img_y =
            (global_max_y - (bounds.origin.y + bounds.size.height)).round() as i64;
        blit(&mut canvas, &rgba, img_x, img_y);
    }
    Ok(canvas)
}

pub(crate) fn capture_window(handle: &str) -> Result<RgbaImage, String> {
    let wid = parse_handle(handle)?;

    // Build a CFArray containing the single window ID.
    let wid_cf = CFNumber::from(wid as i64);
    let wid_ref: CFTypeRef = wid_cf.as_CFTypeRef();
    let array =
        unsafe { CFArray::from_CFTypes(&[wid_ref as *const _ as *const _]) as CFArray<CFNumber> };

    let cg_image = unsafe {
        CGWindowListCreateImageFromArray(
            CGRect::new(
                &core_graphics::geometry::CGPoint::new(0.0, 0.0),
                &core_graphics::geometry::CGSize::new(0.0, 0.0),
            ),
            array.as_concrete_TypeRef() as CFArrayRef,
            kCGWindowImageBestResolution,
        )
    };
    if cg_image.is_null() {
        return Err("Could not capture the selected window.".to_owned());
    }
    let cg_image = unsafe { CGImage::from_ptr(cg_image) };
    cgimage_to_rgba(&cg_image)
}

pub(crate) fn list_windows() -> Result<Vec<WindowChoice>, String> {
    let options = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    let info_array = unsafe { CGWindowListCopyWindowInfo(options, kCGNullWindowID) };
    if info_array.is_null() {
        return Err("Could not list windows.".to_owned());
    }

    let count = unsafe { core_foundation::array::CFArrayGetCount(info_array) };
    let mut windows = Vec::new();

    for i in 0..count {
        let dict_ref = unsafe {
            core_foundation::array::CFArrayGetValueAtIndex(info_array, i)
                as core_foundation::dictionary::CFDictionaryRef
        };
        if dict_ref.is_null() {
            continue;
        }

        // We work directly with the raw CFDictionaryRef to avoid ownership issues.
        let title = cf_dict_string(dict_ref, "kCGWindowName").unwrap_or_default();
        let app = cf_dict_string(dict_ref, "kCGWindowOwnerName").unwrap_or_default();
        let wid = cf_dict_i32(dict_ref, "kCGWindowNumber").unwrap_or(0);
        let layer = cf_dict_i32(dict_ref, "kCGWindowLayer").unwrap_or(1);
        let on_screen = cf_dict_bool(dict_ref, "kCGWindowIsOnscreen");

        // Layer 0 = normal windows.  Skip menu bar (layer -1 to positive
        // non-zero values used by system UI), desktop, and dock.
        if layer != 0 {
            continue;
        }
        if !on_screen {
            continue;
        }
        if title.trim().is_empty() {
            continue;
        }
        if crate::windows::is_rustshot_window(&title) {
            continue;
        }

        let bounds = cf_dict_bounds(dict_ref, "kCGWindowBounds");
        windows.push(WindowChoice {
            handle: format!("{HANDLE_PREFIX}{wid}"),
            title,
            app,
            minimized: false,
            width: bounds.0,
            height: bounds.1,
        });
    }

    unsafe { CFRelease(info_array as CFTypeRef) };

    windows.sort_by_key(|w| w.title.to_lowercase());
    Ok(windows)
}

// ── Helpers ──────────────────────────────────────────────────────────────────

fn active_displays() -> Result<Vec<CGDirectDisplayID>, String> {
    let mut count: u32 = 0;
    let result =
        unsafe { core_graphics::display::CGGetActiveDisplayList(0, std::ptr::null_mut(), &mut count) };
    if result != 0 || count == 0 {
        return Err("Could not query active displays.".to_owned());
    }
    let mut ids = vec![0u32; count as usize];
    let result = unsafe {
        core_graphics::display::CGGetActiveDisplayList(count, ids.as_mut_ptr(), &mut count)
    };
    if result != 0 {
        return Err("Could not list active displays.".to_owned());
    }
    ids.truncate(count as usize);
    Ok(ids)
}

fn parse_handle(handle: &str) -> Result<u32, String> {
    handle
        .trim()
        .strip_prefix(HANDLE_PREFIX)
        .unwrap_or(handle.trim())
        .parse::<u32>()
        .map_err(|_| "The selected window handle is not valid.".to_owned())
}

/// Convert a `CGImage` to an `RgbaImage`.  CGImage pixel data is released by
/// the CGImage drop.  We iterate row-by-row using `CGDataProvider` to access
/// the raw bytes safely.
fn cgimage_to_rgba(cg: &CGImage) -> Result<RgbaImage, String> {
    let width = cg.width() as u32;
    let height = cg.height() as u32;
    if width == 0 || height == 0 {
        return Err("The captured image has zero dimensions.".to_owned());
    }

    let data = cg
        .data_provider()
        .ok_or_else(|| "Could not read capture pixel data.".to_owned())?
        .copy_data();

    let bpc = cg.bits_per_component(); // 8 for standard RGBA/BGRA
    let bpp = cg.bits_per_pixel();     // 32 for 8bpc×4-channel
    let bpr = cg.bytes_per_row();      // stride (may include padding)
    let raw = data.bytes();

    if bpc != 8 || bpp != 32 {
        return Err(format!(
            "Unsupported CGImage format: {bpc} bits/component, {bpp} bits/pixel."
        ));
    }

    let needed = bpr * height as usize;
    if raw.len() < needed {
        return Err("Captured pixel data is shorter than expected.".to_owned());
    }

    // Core Graphics typically returns kCGBitmapByteOrder32Host with
    // kCGImageAlphaPremultipliedFirst, which on little-endian (all Apple
    // Silicon and Intel Macs) is BGRA with pre-multiplied alpha.
    // We un-premultiply and convert to straight RGBA.
    let mut out = vec![0u8; (width * height * 4) as usize];
    for y in 0..height as usize {
        let src_row = &raw[y * bpr..y * bpr + width as usize * 4];
        let dst_row = &mut out[y * width as usize * 4..(y + 1) * width as usize * 4];
        for x in 0..width as usize {
            let b = src_row[x * 4];
            let g = src_row[x * 4 + 1];
            let r = src_row[x * 4 + 2];
            let a = src_row[x * 4 + 3];
            // Undo pre-multiplied alpha.
            let (r, g, b) = if a == 0 {
                (0, 0, 0)
            } else if a == 255 {
                (r, g, b)
            } else {
                let af = a as f32 / 255.0;
                (
                    (r as f32 / af).round().min(255.0) as u8,
                    (g as f32 / af).round().min(255.0) as u8,
                    (b as f32 / af).round().min(255.0) as u8,
                )
            };
            dst_row[x * 4] = r;
            dst_row[x * 4 + 1] = g;
            dst_row[x * 4 + 2] = b;
            dst_row[x * 4 + 3] = a;
        }
    }

    RgbaImage::from_raw(width, height, out)
        .ok_or_else(|| "Could not assemble the captured image.".to_owned())
}

fn blit(canvas: &mut RgbaImage, src: &RgbaImage, x: i64, y: i64) {
    for (px, py, pixel) in src.enumerate_pixels() {
        let dx = x + px as i64;
        let dy = y + py as i64;
        if dx < 0 || dy < 0 {
            continue;
        }
        let dx = dx as u32;
        let dy = dy as u32;
        if dx < canvas.width() && dy < canvas.height() {
            canvas.put_pixel(dx, dy, *pixel);
        }
    }
}

// ── CFDictionary accessors ────────────────────────────────────────────────────
// These operate on a raw CFDictionaryRef to avoid having to take ownership of
// the dict (which is borrowed from the CFArray we don't own).

use core_foundation::dictionary::CFDictionaryRef;

fn cf_dict_value(
    dict: CFDictionaryRef,
    key: &str,
) -> Option<CFTypeRef> {
    let key_cf = CFString::new(key);
    let mut value: CFTypeRef = std::ptr::null();
    let found = unsafe {
        core_foundation::dictionary::CFDictionaryGetValueIfPresent(
            dict,
            key_cf.as_CFTypeRef(),
            &mut value,
        )
    };
    if found != 0 && !value.is_null() {
        Some(value)
    } else {
        None
    }
}

fn cf_dict_string(dict: CFDictionaryRef, key: &str) -> Option<String> {
    let value = cf_dict_value(dict, key)?;
    // SAFETY: We checked it is non-null; treat as CFStringRef and read.
    let cf_str = unsafe { CFString::wrap_under_get_rule(value as _) };
    Some(cf_str.to_string())
}

fn cf_dict_i32(dict: CFDictionaryRef, key: &str) -> Option<i32> {
    let value = cf_dict_value(dict, key)?;
    let cf_num = unsafe { CFNumber::wrap_under_get_rule(value as _) };
    cf_num.to_i32()
}

fn cf_dict_bool(dict: CFDictionaryRef, key: &str) -> bool {
    cf_dict_i32(dict, key).map(|v| v != 0).unwrap_or(false)
}

/// Return the (width, height) of a window from its kCGWindowBounds dict entry.
fn cf_dict_bounds(dict: CFDictionaryRef, key: &str) -> (u32, u32) {
    let value = match cf_dict_value(dict, key) {
        Some(v) => v,
        None => return (0, 0),
    };
    let bounds_dict = unsafe {
        CFDictionary::<CFString, CFNumber>::wrap_under_get_rule(
            value as core_foundation::dictionary::CFDictionaryRef,
        )
    };
    let w = bounds_dict
        .find(CFString::new("Width").as_concrete_TypeRef())
        .and_then(|v| unsafe { CFNumber::wrap_under_get_rule(*v as _).to_i32() })
        .unwrap_or(0)
        .max(0) as u32;
    let h = bounds_dict
        .find(CFString::new("Height").as_concrete_TypeRef())
        .and_then(|v| unsafe { CFNumber::wrap_under_get_rule(*v as _).to_i32() })
        .unwrap_or(0)
        .max(0) as u32;
    (w, h)
}
