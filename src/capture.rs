//! Screenshot capture through the XDG desktop portal (works on KDE Wayland
//! without special permissions). The portal writes a temporary PNG into
//! ~/Pictures; we read it, remove it immediately, and keep only pixels.

use std::collections::HashMap;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use image::RgbaImage;
use percent_encoding::percent_decode_str;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{Fd, OwnedObjectPath, OwnedValue, Value};

const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const KWIN_DEST: &str = "org.kde.KWin";
const KWIN_PATH: &str = "/org/kde/KWin/ScreenShot2";
const KWIN_IFACE: &str = "org.kde.KWin.ScreenShot2";

static PENDING_WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static CAPTURE_ABANDONED: AtomicBool = AtomicBool::new(false);

pub(crate) const HINT_PORTAL: &str = "Check that xdg-desktop-portal is running, then try again.";
pub(crate) const HINT_KWIN: &str =
    "Check that KWin allows ScreenShot2 for RustShot, then try again.";
pub(crate) const HINT_DISK: &str =
    "Check that the temporary folder can be written, then try again.";
pub(crate) const HINT_RETRY: &str = "Try the capture again.";

/// Capture failed, with the next step that matches that failure.
#[derive(Clone, Debug)]
pub struct CaptureFailure {
    pub message: String,
    pub hint: &'static str,
}

impl CaptureFailure {
    pub(crate) fn portal(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: HINT_PORTAL,
        }
    }

    pub(crate) fn kwin(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: HINT_KWIN,
        }
    }

    pub(crate) fn retry(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: HINT_RETRY,
        }
    }
}

impl std::fmt::Display for CaptureFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[cfg(test)]
static TEST_TIMEOUT_MS: Mutex<Option<u64>> = Mutex::new(None);
#[cfg(test)]
static TEST_CAPTURE: Mutex<Option<fn() -> Result<RgbaImage, String>>> = Mutex::new(None);
#[cfg(test)]
static TEST_SERIAL: Mutex<()> = Mutex::new(());

fn capture_wait() -> Duration {
    #[cfg(test)]
    {
        if let Some(ms) = *TEST_TIMEOUT_MS.lock().unwrap_or_else(|e| e.into_inner()) {
            return Duration::from_millis(ms);
        }
    }
    Duration::from_secs(25)
}

fn run_capture() -> Result<RgbaImage, CaptureFailure> {
    #[cfg(test)]
    {
        if let Some(fake) = *TEST_CAPTURE.lock().unwrap_or_else(|e| e.into_inner()) {
            return fake().map_err(CaptureFailure::portal);
        }
    }
    capture_blocking()
}

fn lock_pending() -> std::sync::MutexGuard<'static, Option<JoinHandle<()>>> {
    PENDING_WORKER.lock().unwrap_or_else(|e| e.into_inner())
}

fn reap_finished_worker() {
    let mut pending = lock_pending();
    if pending.as_ref().is_some_and(|handle| handle.is_finished()) {
        if let Some(handle) = pending.take() {
            let _ = handle.join();
        }
        CAPTURE_ABANDONED.store(false, Ordering::SeqCst);
    }
}

fn previous_capture_running() -> bool {
    lock_pending()
        .as_ref()
        .is_some_and(|handle| !handle.is_finished())
}

/// Take one non-interactive full-desktop screenshot. Runs the D-Bus work on a
/// worker thread so a stalled portal cannot hang the supervisor forever.
/// A timed-out worker is kept until it finishes, so a retry cannot start a
/// second capture beside it. The late result is discarded.
pub fn take_screenshot() -> Result<RgbaImage, CaptureFailure> {
    reap_finished_worker();
    if previous_capture_running() {
        return Err(CaptureFailure::retry(
            "The previous screenshot is still finishing.",
        ));
    }

    CAPTURE_ABANDONED.store(false, Ordering::SeqCst);
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let result = run_capture();
        if CAPTURE_ABANDONED.load(Ordering::SeqCst) {
            return;
        }
        let _ = tx.send(result);
    });

    match rx.recv_timeout(capture_wait()) {
        Ok(result) => {
            let _ = handle.join();
            result
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            CAPTURE_ABANDONED.store(true, Ordering::SeqCst);
            *lock_pending() = Some(handle);
            Err(timeout_failure())
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = handle.join();
            Err(timeout_failure())
        }
    }
}

fn timeout_failure() -> CaptureFailure {
    let message = "The screenshot portal did not respond in time.";
    if std::env::var_os("RUSTSHOT_FORCE_PORTAL").is_some() {
        CaptureFailure::portal(message)
    } else {
        CaptureFailure::retry(message)
    }
}

fn capture_blocking() -> Result<RgbaImage, CaptureFailure> {
    // Preferred path on KDE Plasma: KWin's native ScreenShot2 interface, which
    // can grab the workspace without compositing the mouse cursor. It requires
    // the desktop entry to declare the restricted interface; when unavailable
    // (or on other desktops) we fall back to the XDG portal below.
    if std::env::var_os("RUSTSHOT_FORCE_PORTAL").is_none() {
        match capture_kwin() {
            Ok(image) => return Ok(image),
            Err(kwin_err) => {
                return match capture_portal() {
                    Ok(image) => Ok(image),
                    // ScreenShot2 failed and the portal fallback also failed.
                    // Keep the ScreenShot2 error, and point the next step at KWin.
                    Err(_) => Err(CaptureFailure::kwin(kwin_err)),
                };
            }
        }
    }
    capture_portal().map_err(CaptureFailure::portal)
}

fn take_u32(map: &HashMap<String, OwnedValue>, key: &str) -> Result<u32, String> {
    let value = map
        .get(key)
        .ok_or_else(|| format!("KWin screenshot metadata is missing '{key}'."))?
        .try_clone()
        .map_err(|e| format!("Could not read KWin screenshot metadata: {e}"))?;
    u32::try_from(value).map_err(|e| format!("Invalid KWin screenshot metadata '{key}': {e}"))
}

/// Capture the whole workspace through KWin and decode the raw pipe image.
fn capture_kwin() -> Result<RgbaImage, String> {
    let conn =
        Connection::session().map_err(|e| format!("Could not connect to the session bus: {e}"))?;
    let proxy = Proxy::new(&conn, KWIN_DEST, KWIN_PATH, KWIN_IFACE)
        .map_err(|e| format!("Could not create KWin screenshot proxy: {e}"))?;

    let (mut reader, writer) =
        UnixStream::pair().map_err(|e| format!("Could not create capture pipe: {e}"))?;
    let _ = reader.set_read_timeout(Some(Duration::from_secs(10)));

    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("include-cursor", Value::from(false));
    options.insert("include-decoration", Value::from(false));
    options.insert("native-resolution", Value::from(true));

    let fd = Fd::from(OwnedFd::from(writer));
    let meta: HashMap<String, OwnedValue> = proxy
        .call("CaptureWorkspace", &(options, fd))
        .map_err(|e| format!("KWin screenshot request failed: {e}"))?;

    let kind = meta
        .get("type")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| String::try_from(v).ok())
        .unwrap_or_default();
    if kind != "raw" {
        return Err(format!("Unexpected KWin screenshot payload '{kind}'."));
    }
    let width = take_u32(&meta, "width")?;
    let height = take_u32(&meta, "height")?;
    let stride = take_u32(&meta, "stride")? as usize;
    let format = take_u32(&meta, "format")?;
    if width == 0 || height == 0 {
        return Err("KWin returned an empty screenshot.".to_owned());
    }

    let mut buf = Vec::new();
    reader
        .read_to_end(&mut buf)
        .map_err(|e| format!("Could not read KWin screenshot pixels: {e}"))?;

    let (bpp, order) = match format {
        4..=6 => (4usize, PixelOrder::Bgra),
        16..=18 => (4usize, PixelOrder::Rgba),
        13 => (3usize, PixelOrder::Rgb),
        other => return Err(format!("Unsupported KWin pixel format {other}.")),
    };
    let w = width as usize;
    let h = height as usize;
    if stride < w * bpp {
        return Err("KWin returned a malformed screenshot stride.".to_owned());
    }
    let needed = stride
        .checked_mul(h.saturating_sub(1))
        .and_then(|n| n.checked_add(w * bpp))
        .ok_or_else(|| "KWin screenshot dimensions are too large.".to_owned())?;
    if buf.len() < needed {
        return Err("KWin returned an incomplete screenshot.".to_owned());
    }

    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let row = &buf[y * stride..y * stride + w * bpp];
        let dst = &mut out[y * w * 4..(y + 1) * w * 4];
        for x in 0..w {
            let (r, g, b, a) = match order {
                PixelOrder::Bgra => {
                    let p = &row[x * 4..x * 4 + 4];
                    (
                        p[2],
                        p[1],
                        p[0],
                        if format == 5 || format == 6 {
                            p[3]
                        } else {
                            255
                        },
                    )
                }
                PixelOrder::Rgba => (row[x * 4], row[x * 4 + 1], row[x * 4 + 2], 255),
                PixelOrder::Rgb => (row[x * 3], row[x * 3 + 1], row[x * 3 + 2], 255),
            };
            dst[x * 4] = r;
            dst[x * 4 + 1] = g;
            dst[x * 4 + 2] = b;
            dst[x * 4 + 3] = a;
        }
    }
    RgbaImage::from_raw(width, height, out)
        .ok_or_else(|| "Could not assemble the captured image.".to_owned())
}

enum PixelOrder {
    Bgra,
    Rgba,
    Rgb,
}

fn capture_portal() -> Result<RgbaImage, String> {
    let conn =
        Connection::session().map_err(|e| format!("Could not connect to the session bus: {e}"))?;

    let unique = conn
        .unique_name()
        .ok_or_else(|| "The session bus did not assign a name.".to_owned())?
        .to_string();
    // ":1.234" -> "1_234" per the portal request-path specification.
    let sender = unique.trim_start_matches(':').replace('.', "_");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let token = format!("rustshot_{}_{}", std::process::id(), nanos);
    let predicted_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");

    // Subscribe before invoking the portal so a fast response cannot race us.
    let request_proxy = Proxy::new(
        &conn,
        PORTAL_DEST,
        predicted_path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .map_err(|e| format!("Could not create portal request proxy: {e}"))?;
    let signals = request_proxy
        .receive_signal("Response")
        .map_err(|e| format!("Could not listen for the portal response: {e}"))?;

    let screenshot_proxy = Proxy::new(
        &conn,
        PORTAL_DEST,
        PORTAL_PATH,
        "org.freedesktop.portal.Screenshot",
    )
    .map_err(|e| format!("Could not create screenshot proxy: {e}"))?;

    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("interactive", Value::from(false));

    let handle: OwnedObjectPath = screenshot_proxy
        .call("Screenshot", &("", options))
        .map_err(|e| format!("The screenshot portal request failed: {e}"))?;

    let handle_path = handle.as_str().to_owned();
    if handle_path != predicted_path {
        // Extremely unlikely, but honour the returned handle instead.
        let fallback_proxy = Proxy::new(
            &conn,
            PORTAL_DEST,
            handle_path.as_str(),
            "org.freedesktop.portal.Request",
        )
        .map_err(|e| format!("Could not create portal request proxy: {e}"))?;
        let fallback_signals = fallback_proxy
            .receive_signal("Response")
            .map_err(|e| format!("Could not listen for the portal response: {e}"))?;
        return wait_for_response(fallback_signals);
    }

    wait_for_response(signals)
}

fn wait_for_response(
    mut signals: zbus::blocking::proxy::SignalIterator<'_>,
) -> Result<RgbaImage, String> {
    if let Some(msg) = signals.next() {
        let (code, results): (u32, HashMap<String, OwnedValue>) = msg
            .body()
            .deserialize()
            .map_err(|e| format!("Unexpected portal response: {e}"))?;
        return finish_response(code, results);
    }
    Err("The portal response stream ended unexpectedly.".to_owned())
}

fn finish_response(code: u32, results: HashMap<String, OwnedValue>) -> Result<RgbaImage, String> {
    match code {
        0 => {}
        1 => return Err("Screenshot capture was cancelled.".to_owned()),
        _ => return Err("The desktop portal denied the screenshot request.".to_owned()),
    }

    let uri_value = results
        .get("uri")
        .ok_or_else(|| "The portal did not return an image location.".to_owned())?
        .try_clone()
        .map_err(|e| format!("Could not read the portal response: {e}"))?;
    let uri =
        String::try_from(uri_value).map_err(|e| format!("Invalid image URI from portal: {e}"))?;

    let path = uri_to_path(&uri)?;
    load_and_remove_portal_png(&path)
}

/// Open a validated portal PNG and delete that same file afterwards.
/// Used for both a normal capture and a capture that finishes after timeout.
fn load_and_remove_portal_png(path: &Path) -> Result<RgbaImage, String> {
    let image = image::open(path)
        .map_err(|e| format!("Could not read the captured screenshot: {e}"))?
        .to_rgba8();

    // The portal drops its file into the Pictures folder; remove it so the
    // folder stays clean and only the user's explicit Save leaves a file.
    // `uri_to_path` has already required that this path stays inside Pictures.
    let _ = std::fs::remove_file(path);

    Ok(image)
}

fn pictures_dir() -> Result<PathBuf, String> {
    dirs::picture_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Pictures")))
        .ok_or_else(|| "Could not find the Pictures folder.".to_owned())
}

fn uri_to_path(uri: &str) -> Result<PathBuf, String> {
    validated_portal_path(uri, &pictures_dir()?)
}

/// Accept only a local `file://` screenshot whose real path stays inside
/// `pictures`. The returned path is the one that should be opened and deleted.
fn validated_portal_path(uri: &str, pictures: &Path) -> Result<PathBuf, String> {
    let raw = uri
        .strip_prefix("file://")
        .ok_or_else(|| format!("Unsupported screenshot URI: {uri}"))?;
    let raw = raw.strip_prefix("localhost").unwrap_or(raw);
    if !raw.starts_with('/') {
        return Err(format!("Unsupported screenshot URI: {uri}"));
    }
    let decoded = percent_decode_str(raw)
        .decode_utf8()
        .map_err(|e| format!("Could not decode screenshot path: {e}"))?;
    let path = PathBuf::from(decoded.as_ref());
    if !path.is_absolute() {
        return Err(format!("Unsupported screenshot URI: {uri}"));
    }

    let pictures = pictures.canonicalize().map_err(|e| {
        format!(
            "Could not resolve the Pictures folder {}: {e}",
            pictures.display()
        )
    })?;
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("Could not read the captured screenshot: {e}"))?;
    if !canonical.starts_with(&pictures) || canonical == pictures {
        return Err("The portal returned a screenshot outside the Pictures folder.".to_owned());
    }
    if !canonical.is_file() {
        return Err("Could not read the captured screenshot: not a file.".to_owned());
    }

    // Delete the path the portal named, but only when that name itself is
    // inside Pictures. A symlink that resolves outside was already rejected.
    let named = if path
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
        .is_some_and(|parent| parent.starts_with(&pictures))
    {
        path
    } else {
        return Err("The portal returned a screenshot outside the Pictures folder.".to_owned());
    };
    Ok(named)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::fs;
    use std::os::unix::fs::symlink;

    fn unique(label: &str) -> String {
        format!(
            "rustshot-portal-{}-{}-{}",
            std::process::id(),
            label,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        )
    }

    fn write_png(path: &Path) {
        let img = RgbaImage::from_pixel(1, 1, Rgba([12, 34, 56, 255]));
        img.save(path).expect("write test png");
    }

    #[test]
    fn rejects_uri_outside_pictures_and_leaves_the_file() {
        let pictures = pictures_dir().expect("pictures dir");
        let outside_dir = std::env::temp_dir().join(unique("outside"));
        fs::create_dir_all(&outside_dir).unwrap();
        let outside = outside_dir.join("secret.png");
        write_png(&outside);
        let uri = format!("file://{}", outside.display());

        let err = validated_portal_path(&uri, &pictures).unwrap_err();
        assert!(outside.exists(), "outside file must not be deleted");
        assert!(
            err.contains("outside the Pictures folder"),
            "unexpected error: {err}"
        );

        let _ = fs::remove_dir_all(&outside_dir);
    }

    #[test]
    fn rejects_symlink_that_escapes_pictures() {
        let pictures = pictures_dir().expect("pictures dir");
        fs::create_dir_all(&pictures).unwrap();
        let outside_dir = std::env::temp_dir().join(unique("escape"));
        fs::create_dir_all(&outside_dir).unwrap();
        let outside = outside_dir.join("secret.png");
        write_png(&outside);
        let link = pictures.join(format!("{}.png", unique("link")));
        symlink(&outside, &link).unwrap();
        let uri = format!("file://{}", link.display());

        let err = validated_portal_path(&uri, &pictures).unwrap_err();
        assert!(outside.exists(), "escape target must not be deleted");
        assert!(link.exists(), "escaping symlink must not be deleted");
        assert!(err.contains("outside the Pictures folder"));

        let _ = fs::remove_file(&link);
        let _ = fs::remove_dir_all(&outside_dir);
    }

    #[test]
    fn accepts_png_under_pictures_and_removes_it() {
        let pictures = pictures_dir().expect("pictures dir");
        fs::create_dir_all(&pictures).unwrap();
        let shot = pictures.join(format!("{}.png", unique("inside")));
        write_png(&shot);
        let uri = format!("file://{}", shot.display());

        let path = validated_portal_path(&uri, &pictures).expect("path under Pictures");
        let image = image::open(&path).expect("open portal png").to_rgba8();
        assert_eq!(image.dimensions(), (1, 1));
        fs::remove_file(&path).expect("remove portal png");
        assert!(!shot.exists());
    }

    fn with_fake_capture(
        timeout_ms: u64,
        fake: fn() -> Result<RgbaImage, String>,
        body: impl FnOnce(),
    ) {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        *TEST_TIMEOUT_MS.lock().unwrap_or_else(|e| e.into_inner()) = Some(timeout_ms);
        *TEST_CAPTURE.lock().unwrap_or_else(|e| e.into_inner()) = Some(fake);
        body();
        // Let a timed-out worker finish before the next test reuses the hook.
        for _ in 0..50 {
            reap_finished_worker();
            if !previous_capture_running() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        *TEST_CAPTURE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *TEST_TIMEOUT_MS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn slow_capture() -> Result<RgbaImage, String> {
        IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
        let now = IN_FLIGHT.load(Ordering::SeqCst);
        MAX_IN_FLIGHT.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(250));
        IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
        Ok(RgbaImage::from_pixel(1, 1, Rgba([1, 2, 3, 255])))
    }

    fn late_portal_capture() -> Result<RgbaImage, String> {
        std::thread::sleep(Duration::from_millis(200));
        let pictures = pictures_dir().expect("pictures dir");
        fs::create_dir_all(&pictures).unwrap();
        let shot = pictures.join(format!("{}.png", unique("late")));
        write_png(&shot);
        let uri = format!("file://{}", shot.display());
        let path = validated_portal_path(&uri, &pictures).expect("late portal path");
        let image = load_and_remove_portal_png(&path)?;
        assert!(!shot.exists(), "late portal file must be removed");
        Ok(image)
    }

    static IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static MAX_IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    #[test]
    fn timeout_does_not_start_a_second_capture_beside_retry() {
        IN_FLIGHT.store(0, Ordering::SeqCst);
        MAX_IN_FLIGHT.store(0, Ordering::SeqCst);
        with_fake_capture(40, slow_capture, || {
            let err = take_screenshot().unwrap_err();
            assert!(
                err.message.contains("did not respond in time"),
                "unexpected timeout error: {err}"
            );
            let retry = take_screenshot().unwrap_err();
            assert!(
                retry.message.contains("still finishing"),
                "retry started while the first capture was running: {retry}"
            );
            assert_eq!(retry.hint, HINT_RETRY);
            assert_eq!(MAX_IN_FLIGHT.load(Ordering::SeqCst), 1);
        });
    }

    #[test]
    fn late_portal_file_is_removed_after_timeout() {
        with_fake_capture(40, late_portal_capture, || {
            let err = take_screenshot().unwrap_err();
            assert!(err.message.contains("did not respond in time"));
            for _ in 0..50 {
                reap_finished_worker();
                if !previous_capture_running() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let leftovers: Vec<_> = fs::read_dir(pictures_dir().unwrap())
                .unwrap()
                .flatten()
                .filter(|e| {
                    e.file_name().to_string_lossy().contains("rustshot-portal-")
                        && e.file_name().to_string_lossy().contains("late")
                })
                .collect();
            assert!(
                leftovers.is_empty(),
                "late portal file was left in Pictures: {leftovers:?}"
            );
        });
    }

    #[test]
    fn recovery_hints_follow_the_failure() {
        let portal = CaptureFailure::portal("The screenshot portal request failed.");
        let kwin = CaptureFailure::kwin("KWin screenshot request failed.");
        assert_eq!(portal.hint, HINT_PORTAL);
        assert_eq!(kwin.hint, HINT_KWIN);
        assert_eq!(CaptureFailure::retry("still finishing").hint, HINT_RETRY);
        assert_ne!(portal.hint, HINT_DISK);
        assert_ne!(kwin.hint, HINT_PORTAL);
        assert_ne!(HINT_PORTAL, HINT_DISK);
    }
}
