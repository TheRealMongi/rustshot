//! Save, copy preparation, filename checks, and overwrite decisions.
//! This module has no egui types, so the rules can be tested without a window.

use std::path::{Path, PathBuf};

use image::RgbaImage;

pub(crate) fn default_pictures_dir() -> PathBuf {
    if let Some(pic) = dirs::picture_dir() {
        return pic.join("Screenshots");
    }
    if let Some(home) = dirs::home_dir() {
        return home.join("Pictures").join("Screenshots");
    }
    PathBuf::from(".")
}

pub(crate) fn default_filename() -> String {
    format!(
        "rustshot-{}.png",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
    )
}

/// Keep `preferred` when that name is free in `folder`. Otherwise add `-2`,
/// `-3`, and so on before `.png` so a later save cannot replace an earlier file.
pub(crate) fn unused_filename(folder: &Path, preferred: &str) -> String {
    let mut name = preferred.trim().to_owned();
    if name.is_empty() {
        name = default_filename();
    }
    if !name.to_lowercase().ends_with(".png") {
        name.push_str(".png");
    }
    if !folder.join(&name).exists() {
        return name;
    }
    let stem = Path::new(&name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("rustshot");
    for n in 2..10_000 {
        let candidate = format!("{stem}-{n}.png");
        if !folder.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{stem}-{}.png", std::process::id())
}

pub(crate) fn pretty_folder(path: &str) -> String {
    let trimmed = path.trim();
    if let Some(home) = dirs::home_dir() {
        let home = home.to_string_lossy();
        if trimmed == home.as_ref() {
            return "~".to_owned();
        }
        if let Some(rest) = trimmed.strip_prefix(home.as_ref()) {
            if let Some(rest) = rest.strip_prefix('/').or_else(|| rest.strip_prefix('\\')) {
                return format!("~/{rest}");
            }
        }
    }
    trimmed.to_owned()
}

/// Resolve a filename and folder into a target PNG path.
/// Used by the preview save action and by unit tests that do not open a window.
pub(crate) fn resolve_save_target(filename: &str, folder: &str) -> Result<PathBuf, String> {
    let trimmed = filename.trim();
    if trimmed.is_empty() {
        return Err("Enter a file name before saving.".to_owned());
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        return Err("The file name can't contain slashes.".to_owned());
    }
    let folder_str = folder.trim();
    if folder_str.is_empty() {
        return Err("Choose a folder before saving.".to_owned());
    }
    let folder = expand_tilde(folder_str);
    let mut name = trimmed.to_owned();
    if !name.to_lowercase().ends_with(".png") {
        name.push_str(".png");
    }
    Ok(folder.join(name))
}

/// True when saving `path` must wait for a second confirmation click.
/// Save PNG writes a new unused name after this preview has already saved.
/// Save As can still replace the path this preview just wrote, or the path
/// already being confirmed. `--auto-save` does not use this check.
pub(crate) fn needs_overwrite_confirm(
    path: &Path,
    just_saved: Option<&Path>,
    confirming_path: Option<&Path>,
) -> bool {
    path.exists() && just_saved != Some(path) && confirming_path != Some(path)
}

pub(crate) fn expand_tilde(input: &str) -> PathBuf {
    let trimmed = input.trim();
    if trimmed == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

pub(crate) fn ensure_png_extension(mut path: PathBuf) -> PathBuf {
    let has_png = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("png"))
        .unwrap_or(false);
    if !has_png {
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            let new_name = format!("{name}.png");
            path.set_file_name(new_name);
        } else {
            path.set_file_name("screenshot.png");
        }
    }
    path
}

/// Write an already prepared preview image to `path`.
pub(crate) fn write_png(img: &RgbaImage, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Couldn't create folder {}: {e}", parent.display()))?;
        }
    }
    img.save(path)
        .map_err(|e| format!("Couldn't save {}: {e}", path.display()))
}

/// Pixel payload ready to hand to the clipboard.
pub(crate) struct CopyImage<'a> {
    pub width: usize,
    pub height: usize,
    pub bytes: &'a [u8],
}

pub(crate) fn prepare_copy(img: &RgbaImage) -> CopyImage<'_> {
    CopyImage {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: img.as_raw(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_target_rejects_slashes_in_the_file_name() {
        let err = resolve_save_target("shot/../secret", "/tmp/shots").unwrap_err();
        assert!(err.contains("slashes"), "unexpected error: {err}");
        let err = resolve_save_target(r"shot\secret", "/tmp/shots").unwrap_err();
        assert!(err.contains("slashes"), "unexpected error: {err}");
    }

    #[test]
    fn save_target_appends_png_when_missing() {
        let path = resolve_save_target("holiday", "/tmp/shots").expect("plain name");
        assert_eq!(path, PathBuf::from("/tmp/shots/holiday.png"));

        let path = resolve_save_target("holiday.PNG", "/tmp/shots").expect("png suffix");
        assert_eq!(path, PathBuf::from("/tmp/shots/holiday.PNG"));
    }

    #[test]
    fn save_target_rejects_empty_name_or_folder() {
        assert!(resolve_save_target("  ", "/tmp/shots").is_err());
        assert!(resolve_save_target("shot", "  ").is_err());
    }

    #[test]
    fn unused_filename_keeps_a_free_name_and_suffixes_a_taken_one() {
        let dir = std::env::temp_dir().join(format!(
            "rustshot-unused-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            unused_filename(&dir, "rustshot-2026-12-28_14-05-23.png"),
            "rustshot-2026-12-28_14-05-23.png"
        );
        std::fs::write(dir.join("rustshot-2026-12-28_14-05-23.png"), b"first").unwrap();
        assert_eq!(
            unused_filename(&dir, "rustshot-2026-12-28_14-05-23.png"),
            "rustshot-2026-12-28_14-05-23-2.png"
        );
        std::fs::write(dir.join("rustshot-2026-12-28_14-05-23-2.png"), b"second").unwrap();
        assert_eq!(
            unused_filename(&dir, "rustshot-2026-12-28_14-05-23.png"),
            "rustshot-2026-12-28_14-05-23-3.png"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn overwrite_confirm_waits_for_existing_file_unless_just_saved() {
        let dir = std::env::temp_dir().join(format!(
            "rustshot-overwrite-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let existing = dir.join("shot.png");
        std::fs::write(&existing, b"old").unwrap();
        let missing = dir.join("new.png");

        assert!(needs_overwrite_confirm(&existing, None, None));
        assert!(!needs_overwrite_confirm(
            &existing,
            Some(existing.as_path()),
            None
        ));
        assert!(!needs_overwrite_confirm(
            &existing,
            None,
            Some(existing.as_path())
        ));
        assert!(!needs_overwrite_confirm(&missing, None, None));

        // Save As must leave an existing file untouched until the confirm click.
        let before = std::fs::read(&existing).unwrap();
        if needs_overwrite_confirm(&existing, None, None) {
            // first Save As return: do not write
        } else {
            std::fs::write(&existing, b"replaced").unwrap();
        }
        assert_eq!(std::fs::read(&existing).unwrap(), before);

        // Second click confirms the same path, so the write may proceed.
        assert!(!needs_overwrite_confirm(
            &existing,
            None,
            Some(existing.as_path())
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prepare_copy_exposes_the_preview_pixels() {
        let img = RgbaImage::from_pixel(2, 1, image::Rgba([1, 2, 3, 255]));
        let prepared = prepare_copy(&img);
        assert_eq!(prepared.width, 2);
        assert_eq!(prepared.height, 1);
        assert_eq!(prepared.bytes, img.as_raw());
    }
}
