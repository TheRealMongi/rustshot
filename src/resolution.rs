//! Output resolution presets for captures.
//!
//! HighRes is the default and keeps the native pixel dimensions. The lower
//! presets are opt-in starting sizes: the preview keeps the native capture as
//! its master, lets the crop and output size be changed with the mouse or
//! fields, and only renders the selected output dimensions when saving or
//! copying — so the size can still be changed afterwards.

use image::{imageops::FilterType, RgbaImage};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    HighRes,
    P720,
    P480,
}

impl Resolution {
    pub const ALL: [Resolution; 3] = [Resolution::HighRes, Resolution::P720, Resolution::P480];

    pub fn as_str(self) -> &'static str {
        match self {
            Resolution::HighRes => "highres",
            Resolution::P720 => "720p",
            Resolution::P480 => "480p",
        }
    }

    pub fn parse(value: &str) -> Resolution {
        Self::parse_cli(value).unwrap_or(Resolution::HighRes)
    }

    /// Parse a `--resolution` value. Unknown text is rejected.
    pub fn parse_cli(value: &str) -> Result<Resolution, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "highres" => Ok(Resolution::HighRes),
            "720p" | "720" => Ok(Resolution::P720),
            "480p" | "480" => Ok(Resolution::P480),
            other => Err(format!(
                "unknown resolution '{other}'. Allowed values: highres, 720p, 480p"
            )),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Resolution::HighRes => "HighRes",
            Resolution::P720 => "720p",
            Resolution::P480 => "480p",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Resolution::HighRes => "Native pixels — adjustable in preview",
            Resolution::P720 => "1280 × 720 max — adjustable in preview",
            Resolution::P480 => "854 × 480 max — adjustable in preview",
        }
    }

    pub fn next(self) -> Resolution {
        match self {
            Resolution::HighRes => Resolution::P720,
            Resolution::P720 => Resolution::P480,
            Resolution::P480 => Resolution::HighRes,
        }
    }

    /// Maximum `(width, height)` for a downgraded preset, or `None` for native.
    pub fn max_size(self) -> Option<(u32, u32)> {
        match self {
            Resolution::HighRes => None,
            Resolution::P720 => Some((1280, 720)),
            Resolution::P480 => Some((854, 480)),
        }
    }

    /// Output dimensions this preset would produce from a `width × height`
    /// source. Never upscales.
    pub fn target_size(self, width: u32, height: u32) -> (u32, u32) {
        if width == 0 || height == 0 {
            return (width, height);
        }
        let Some((max_w, max_h)) = self.max_size() else {
            return (width, height);
        };
        if width <= max_w && height <= max_h {
            return (width, height);
        }
        let scale = (max_w as f64 / width as f64).min(max_h as f64 / height as f64);
        let new_w = ((width as f64 * scale).round() as u32).clamp(1, max_w);
        let new_h = ((height as f64 * scale).round() as u32).clamp(1, max_h);
        (new_w, new_h)
    }

    /// Resample a source image to specific output pixels. Output dimensions
    /// are clamped to the source size, so this only ever downsizes.
    pub fn resize_to(source: &RgbaImage, target_w: u32, target_h: u32) -> RgbaImage {
        let sw = source.width().max(1);
        let sh = source.height().max(1);
        let tw = target_w.clamp(1, sw);
        let th = target_h.clamp(1, sh);
        if tw == source.width() && th == source.height() {
            return source.clone();
        }
        image::imageops::resize(source, tw, th, FilterType::Lanczos3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_known_presets_and_defaults_to_highres() {
        assert_eq!(Resolution::parse("720p"), Resolution::P720);
        assert_eq!(Resolution::parse("720"), Resolution::P720);
        assert_eq!(Resolution::parse(" 480P "), Resolution::P480);
        assert_eq!(Resolution::parse("480"), Resolution::P480);
        assert_eq!(Resolution::parse("highres"), Resolution::HighRes);
        assert_eq!(Resolution::parse("unknown"), Resolution::HighRes);
        assert_eq!(Resolution::parse(""), Resolution::HighRes);
    }

    #[test]
    fn parse_cli_rejects_an_unknown_resolution() {
        assert_eq!(
            Resolution::parse_cli("highres").unwrap(),
            Resolution::HighRes
        );
        assert_eq!(Resolution::parse_cli("720p").unwrap(), Resolution::P720);
        let err = Resolution::parse_cli("huge").unwrap_err();
        assert!(err.contains("huge"), "unexpected error: {err}");
        assert!(err.contains("highres"), "unexpected error: {err}");
        assert!(err.contains("720p"), "unexpected error: {err}");
        assert!(err.contains("480p"), "unexpected error: {err}");
    }
}
