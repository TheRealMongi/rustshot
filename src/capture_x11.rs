//! X11 fallback capture and window listing for Linux desktops without KWin.

#![cfg(target_os = "linux")]

use image::{Rgba, RgbaImage};
use x11rb::connection::Connection;
use x11rb::protocol::composite::ConnectionExt as CompositeExt;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, ImageFormat, MapState, Window,
};
use x11rb::rust_connection::RustConnection;

use crate::windows::WindowChoice;

const HANDLE_PREFIX: &str = "x11:";

pub(crate) fn is_x11_handle(handle: &str) -> bool {
    handle.starts_with(HANDLE_PREFIX)
}

pub(crate) fn capture_workspace() -> Result<RgbaImage, String> {
    let (conn, screen_num) = connect()?;
    let root = conn.setup().roots[screen_num].root;
    match capture_drawable(&conn, root) {
        Ok(image) => Ok(image),
        Err(root_err) => composite_workspace(&conn, root).map_err(|_| root_err),
    }
}

pub(crate) fn capture_window(handle: &str) -> Result<RgbaImage, String> {
    let window = parse_handle(handle)?;
    let (conn, _) = connect()?;
    capture_drawable(&conn, window)
}

pub(crate) fn list_windows() -> Result<Vec<WindowChoice>, String> {
    let (conn, screen_num) = connect()?;
    let root = conn.setup().roots[screen_num].root;
    let client_list = intern(&conn, b"_NET_CLIENT_LIST")?;
    let utf8 = intern(&conn, b"UTF8_STRING").unwrap_or(AtomEnum::STRING.into());
    let net_wm_name = intern(&conn, b"_NET_WM_NAME").ok();
    let wm_class = intern(&conn, b"WM_CLASS").ok();
    let reply = conn
        .get_property(false, root, client_list, AtomEnum::WINDOW, 0, 4096)
        .map_err(|e| format!("Could not list X11 windows: {e}"))?
        .reply()
        .map_err(|e| format!("Could not list X11 windows: {e}"))?;
    let ids: Vec<Window> = reply
        .value32()
        .map(|values| values.collect())
        .unwrap_or_default();

    let mut windows = Vec::new();
    for id in ids {
        let title = window_title(&conn, id, net_wm_name, utf8);
        if title.trim().is_empty() || crate::windows::is_rustshot_window(&title) {
            continue;
        }
        let geom = match conn.get_geometry(id) {
            Ok(cookie) => cookie.reply().ok(),
            Err(_) => None,
        };
        windows.push(WindowChoice {
            handle: format!("{HANDLE_PREFIX}{id}"),
            title,
            app: window_class(&conn, id, wm_class),
            minimized: false,
            width: geom.as_ref().map(|g| u32::from(g.width)).unwrap_or(0),
            height: geom.as_ref().map(|g| u32::from(g.height)).unwrap_or(0),
        });
    }
    windows.sort_by_key(|a| a.title.to_lowercase());
    Ok(windows)
}

pub(crate) fn raise_window(titles: &[&str]) -> bool {
    let Ok((conn, screen_num)) = connect() else {
        return false;
    };
    let root = conn.setup().roots[screen_num].root;
    let Ok(client_list) = intern(&conn, b"_NET_CLIENT_LIST") else {
        return false;
    };
    let utf8 = intern(&conn, b"UTF8_STRING").unwrap_or(AtomEnum::STRING.into());
    let net_wm_name = intern(&conn, b"_NET_WM_NAME").ok();
    let Ok(reply) = conn
        .get_property(false, root, client_list, AtomEnum::WINDOW, 0, 4096)
        .map_err(|e| e.to_string())
        .and_then(|cookie| cookie.reply().map_err(|e| e.to_string()))
    else {
        return false;
    };
    let ids: Vec<Window> = reply
        .value32()
        .map(|values| values.collect())
        .unwrap_or_default();
    let mut chosen = None;
    let mut chosen_rank = titles.len();
    for id in ids {
        let title = window_title(&conn, id, net_wm_name, utf8);
        let Some(rank) = titles.iter().position(|candidate| *candidate == title) else {
            continue;
        };
        if rank < chosen_rank {
            chosen = Some(id);
            chosen_rank = rank;
        }
    }
    let Some(window) = chosen else {
        return false;
    };
    let Ok(active) = intern(&conn, b"_NET_ACTIVE_WINDOW") else {
        return false;
    };
    let event = ClientMessageEvent::new(32, window, active, [1, 0, 0, 0, 0]);
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )
    .ok()
    .and_then(|cookie| cookie.check().ok())
    .is_some()
        && conn.flush().is_ok()
}

fn connect() -> Result<(RustConnection, usize), String> {
    RustConnection::connect(None).map_err(|e| format!("Could not connect to the X11 display: {e}"))
}

fn intern(conn: &RustConnection, name: &[u8]) -> Result<u32, String> {
    conn.intern_atom(false, name)
        .map_err(|e| format!("Could not look up an X11 atom: {e}"))?
        .reply()
        .map(|reply| reply.atom)
        .map_err(|e| format!("Could not look up an X11 atom: {e}"))
}

fn parse_handle(handle: &str) -> Result<Window, String> {
    handle
        .trim()
        .strip_prefix(HANDLE_PREFIX)
        .unwrap_or(handle.trim())
        .parse::<u32>()
        .map_err(|_| "The selected window handle is not valid.".to_owned())
}

fn capture_drawable(conn: &RustConnection, drawable: u32) -> Result<RgbaImage, String> {
    let geom = conn
        .get_geometry(drawable)
        .map_err(|e| format!("Could not read the X11 window size: {e}"))?
        .reply()
        .map_err(|e| format!("Could not read the X11 window size: {e}"))?;
    if geom.width == 0 || geom.height == 0 {
        return Err("The X11 capture target has an empty size.".to_owned());
    }
    match get_image(conn, drawable, geom.width, geom.height) {
        Ok(image) => Ok(image),
        Err(direct_err) => {
            capture_via_composite(conn, drawable, geom.width, geom.height).map_err(|_| direct_err)
        }
    }
}

fn get_image(
    conn: &RustConnection,
    drawable: u32,
    width: u16,
    height: u16,
) -> Result<RgbaImage, String> {
    let image = conn
        .get_image(ImageFormat::Z_PIXMAP, drawable, 0, 0, width, height, !0)
        .map_err(|e| format!("Could not capture X11 pixels: {e}"))?
        .reply()
        .map_err(|e| format!("Could not capture X11 pixels: {e}"))?;
    decode_zpixmap(&image.data, width, height, image.depth)
}

fn capture_via_composite(
    conn: &RustConnection,
    window: Window,
    width: u16,
    height: u16,
) -> Result<RgbaImage, String> {
    conn.composite_query_version(0, 4)
        .map_err(|e| format!("Could not use X11 Composite: {e}"))?
        .reply()
        .map_err(|e| format!("Could not use X11 Composite: {e}"))?;
    let pixmap = conn
        .generate_id()
        .map_err(|e| format!("Could not create an X11 capture pixmap: {e}"))?;
    conn.composite_name_window_pixmap(window, pixmap)
        .map_err(|e| format!("Could not name the X11 window pixmap: {e}"))?
        .check()
        .map_err(|e| format!("Could not name the X11 window pixmap: {e}"))?;
    let image = get_image(conn, pixmap, width, height);
    let _ = conn.free_pixmap(pixmap);
    image
}

fn composite_workspace(conn: &RustConnection, root: Window) -> Result<RgbaImage, String> {
    let geom = conn
        .get_geometry(root)
        .map_err(|e| format!("Could not read the X11 screen size: {e}"))?
        .reply()
        .map_err(|e| format!("Could not read the X11 screen size: {e}"))?;
    let tree = conn
        .query_tree(root)
        .map_err(|e| format!("Could not list X11 windows: {e}"))?
        .reply()
        .map_err(|e| format!("Could not list X11 windows: {e}"))?;
    let mut canvas = RgbaImage::from_pixel(
        u32::from(geom.width),
        u32::from(geom.height),
        Rgba([0, 0, 0, 255]),
    );
    let mut painted = false;
    for child in tree.children {
        let Ok(attrs) = conn
            .get_window_attributes(child)
            .map_err(|e| e.to_string())
            .and_then(|cookie| cookie.reply().map_err(|e| e.to_string()))
        else {
            continue;
        };
        if attrs.map_state != MapState::VIEWABLE {
            continue;
        }
        let Ok(child_geom) = conn
            .get_geometry(child)
            .map_err(|e| e.to_string())
            .and_then(|cookie| cookie.reply().map_err(|e| e.to_string()))
        else {
            continue;
        };
        let Ok(image) = capture_drawable(conn, child) else {
            continue;
        };
        blit(
            &mut canvas,
            &image,
            i32::from(child_geom.x),
            i32::from(child_geom.y),
        );
        painted = true;
    }
    if painted {
        Ok(canvas)
    } else {
        Err("Could not capture X11 pixels.".to_owned())
    }
}

fn blit(canvas: &mut RgbaImage, image: &RgbaImage, x: i32, y: i32) {
    for (px, py, pixel) in image.enumerate_pixels() {
        let dx = x + px as i32;
        let dy = y + py as i32;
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

fn decode_zpixmap(data: &[u8], width: u16, height: u16, depth: u8) -> Result<RgbaImage, String> {
    let width = u32::from(width);
    let height = u32::from(height);
    let bpp = if depth > 16 { 4 } else { 2 };
    let needed = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(bpp))
        .ok_or_else(|| "The X11 screenshot dimensions are too large.".to_owned())?;
    if data.len() < needed {
        return Err("X11 returned an incomplete screenshot.".to_owned());
    }
    let mut out = RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let offset = ((y * width + x) as usize) * bpp;
            let pixel = if bpp == 4 {
                Rgba([data[offset + 2], data[offset + 1], data[offset], 255])
            } else {
                let value = u16::from_le_bytes([data[offset], data[offset + 1]]);
                let r = ((value >> 11) & 0x1f) as u8;
                let g = ((value >> 5) & 0x3f) as u8;
                let b = (value & 0x1f) as u8;
                Rgba([r << 3, g << 2, b << 3, 255])
            };
            out.put_pixel(x, y, pixel);
        }
    }
    Ok(out)
}

fn window_title(
    conn: &RustConnection,
    window: Window,
    net_wm_name: Option<u32>,
    utf8: u32,
) -> String {
    if let Some(atom) = net_wm_name {
        if let Ok(text) = property_string(conn, window, atom, utf8) {
            if !text.is_empty() {
                return text;
            }
        }
    }
    property_string(
        conn,
        window,
        AtomEnum::WM_NAME.into(),
        AtomEnum::STRING.into(),
    )
    .unwrap_or_default()
}

fn window_class(conn: &RustConnection, window: Window, wm_class: Option<u32>) -> String {
    let Some(atom) = wm_class else {
        return String::new();
    };
    property_string(conn, window, atom, AtomEnum::STRING.into())
        .unwrap_or_default()
        .split('\0')
        .find(|part| !part.is_empty())
        .unwrap_or("")
        .to_owned()
}

fn property_string(
    conn: &RustConnection,
    window: Window,
    property: u32,
    kind: u32,
) -> Result<String, String> {
    let reply = conn
        .get_property(false, window, property, kind, 0, 1024)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&reply.value)
        .trim_end_matches('\0')
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x11_fallback_lists_and_captures_when_a_display_is_available() {
        if connect().is_err() {
            return;
        }
        let windows = list_windows().expect("list X11 windows");
        assert!(
            windows
                .iter()
                .all(|window| window.handle.starts_with(HANDLE_PREFIX)),
            "X11 handles should keep the x11: prefix"
        );
        let image = capture_workspace().expect("capture X11 workspace");
        assert!(image.width() > 0 && image.height() > 0);
        if let Some(window) = windows
            .iter()
            .find(|window| window.width > 1 && window.height > 1)
        {
            let shot = capture_window(&window.handle).expect("capture X11 window");
            assert!(shot.width() > 0 && shot.height() > 0);
        }
    }
}
