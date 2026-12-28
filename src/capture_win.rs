//! Windows screen and window capture through GDI.

#![cfg(windows)]

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::ptr;

use image::RgbaImage;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, TRUE};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    GetWindowDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    HBITMAP, HDC, SRCCOPY,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetSystemMetrics, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetProcessDPIAware,
    GWL_EXSTYLE, PW_RENDERFULLCONTENT, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, WS_EX_TOOLWINDOW,
};

use crate::windows::WindowChoice;

pub(crate) fn prepare() {
    unsafe {
        SetProcessDPIAware();
    }
}

pub(crate) fn capture_workspace() -> Result<RgbaImage, String> {
    prepare();
    let x = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let y = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
    if width <= 0 || height <= 0 {
        return Err("Windows returned an empty desktop size.".to_owned());
    }
    capture_from_dc(unsafe { GetDC(ptr::null_mut()) }, x, y, width, height, true)
}

pub(crate) fn capture_window(handle: &str) -> Result<RgbaImage, String> {
    prepare();
    let hwnd = parse_hwnd(handle)?;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return Err("The selected window is no longer available.".to_owned());
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return Err("The selected window has an empty size.".to_owned());
    }

    let screen = unsafe { GetDC(ptr::null_mut()) };
    if screen.is_null() {
        return Err("Could not open the screen for window capture.".to_owned());
    }
    let memory = unsafe { CreateCompatibleDC(screen) };
    let bitmap = unsafe { CreateCompatibleBitmap(screen, width, height) };
    if memory.is_null() || bitmap.is_null() {
        unsafe {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !memory.is_null() {
                DeleteDC(memory);
            }
            ReleaseDC(ptr::null_mut(), screen);
        }
        return Err("Could not create a window capture buffer.".to_owned());
    }
    let previous = unsafe { SelectObject(memory, bitmap) };
    let printed = unsafe { PrintWindow(hwnd, memory, PW_RENDERFULLCONTENT) };
    if printed == 0 {
        let window_dc = unsafe { GetWindowDC(hwnd) };
        if !window_dc.is_null() {
            unsafe {
                BitBlt(memory, 0, 0, width, height, window_dc, 0, 0, SRCCOPY);
                ReleaseDC(hwnd, window_dc);
            }
        }
    }
    let image = read_bitmap(memory, bitmap, width, height);
    unsafe {
        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(ptr::null_mut(), screen);
    }
    image
}

pub(crate) fn list_windows() -> Result<Vec<WindowChoice>, String> {
    prepare();
    let mut windows: Vec<WindowChoice> = Vec::new();
    let ok = unsafe { EnumWindows(Some(enum_window), &mut windows as *mut _ as LPARAM) };
    if ok == 0 {
        return Err("Could not list open windows.".to_owned());
    }
    windows.sort_by(|a, b| {
        a.minimized
            .cmp(&b.minimized)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    Ok(windows)
}

unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let windows = &mut *(lparam as *mut Vec<WindowChoice>);
    if IsWindowVisible(hwnd) == 0 {
        return TRUE;
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex_style & WS_EX_TOOLWINDOW != 0 {
        return TRUE;
    }
    let title = window_title(hwnd);
    if title.trim().is_empty() || crate::windows::is_rustshot_window(&title) {
        return TRUE;
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let _ = GetWindowRect(hwnd, &mut rect);
    windows.push(WindowChoice {
        handle: hwnd_handle(hwnd),
        title,
        app: window_app(hwnd),
        minimized: IsIconic(hwnd) != 0,
        width: (rect.right - rect.left).max(0) as u32,
        height: (rect.bottom - rect.top).max(0) as u32,
    });
    TRUE
}

fn capture_from_dc(
    source: HDC,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    release_screen: bool,
) -> Result<RgbaImage, String> {
    if source.is_null() {
        return Err("Could not open the screen for capture.".to_owned());
    }
    let memory = unsafe { CreateCompatibleDC(source) };
    let bitmap = unsafe { CreateCompatibleBitmap(source, width, height) };
    if memory.is_null() || bitmap.is_null() {
        unsafe {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !memory.is_null() {
                DeleteDC(memory);
            }
            if release_screen {
                ReleaseDC(ptr::null_mut(), source);
            }
        }
        return Err("Could not create a capture buffer.".to_owned());
    }
    let previous = unsafe { SelectObject(memory, bitmap) };
    let copied = unsafe { BitBlt(memory, 0, 0, width, height, source, x, y, SRCCOPY) };
    let image = if copied == 0 {
        Err("Windows could not copy the screen pixels.".to_owned())
    } else {
        read_bitmap(memory, bitmap, width, height)
    };
    unsafe {
        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        if release_screen {
            ReleaseDC(ptr::null_mut(), source);
        }
    }
    image
}

fn read_bitmap(hdc: HDC, bitmap: HBITMAP, width: i32, height: i32) -> Result<RgbaImage, String> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [unsafe { std::mem::zeroed() }],
    };
    let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
    let copied = unsafe {
        GetDIBits(
            hdc,
            bitmap,
            0,
            height as u32,
            pixels.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    if copied == 0 {
        return Err("Windows could not read the captured pixels.".to_owned());
    }
    for chunk in pixels.as_chunks_mut::<4>().0 {
        chunk.swap(0, 2);
        chunk[3] = 255;
    }
    RgbaImage::from_raw(width as u32, height as u32, pixels)
        .ok_or_else(|| "Could not assemble the captured image.".to_owned())
}

fn parse_hwnd(handle: &str) -> Result<HWND, String> {
    let value = handle
        .trim()
        .parse::<isize>()
        .map_err(|_| "The selected window handle is not valid.".to_owned())?;
    if value == 0 {
        return Err("The selected window handle is not valid.".to_owned());
    }
    Ok(value as HWND)
}

fn hwnd_handle(hwnd: HWND) -> String {
    (hwnd as isize).to_string()
}

fn window_title(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let written = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if written <= 0 {
        return String::new();
    }
    OsString::from_wide(&buf[..written as usize])
        .to_string_lossy()
        .into_owned()
}

fn window_app(hwnd: HWND) -> String {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == 0 {
        return String::new();
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return String::new();
    }
    let mut buf = vec![0u16; 260];
    let mut size = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut size)
    };
    unsafe {
        windows_sys::Win32::Foundation::CloseHandle(process);
    }
    if ok == 0 || size == 0 {
        return String::new();
    }
    let path = OsString::from_wide(&buf[..size as usize]);
    std::path::Path::new(&path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}
