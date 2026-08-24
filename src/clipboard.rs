use egui::{ColorImage, Rect};
use image::RgbaImage;
use log::{error, info};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

/// 2K resolution used for clipboard screenshots.
pub const CLIPBOARD_CAPTURE_WIDTH: u32 = 2560;
pub const CLIPBOARD_CAPTURE_HEIGHT: u32 = 1440;

/// 1080p resolution used for clipboard GIF recordings.
pub const GIF_CAPTURE_WIDTH: u32 = 1920;
pub const GIF_CAPTURE_HEIGHT: u32 = 1080;

/// Temporary capture files removed automatically when the editor closes.
pub struct TempCaptureStorage {
    dir: PathBuf,
    counter: AtomicUsize,
}

impl TempCaptureStorage {
    pub fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("ssbh_editor_{}", std::process::id()));
        if let Err(e) = std::fs::create_dir_all(&dir) {
            error!("Failed to create temporary capture directory at {dir:?}: {e}");
        }
        Self {
            dir,
            counter: AtomicUsize::new(0),
        }
    }

    pub fn next_path(&self, extension: &str) -> PathBuf {
        let index = self.counter.fetch_add(1, Ordering::Relaxed);
        self.dir.join(format!("capture_{index}.{extension}"))
    }
}

impl Default for TempCaptureStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TempCaptureStorage {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.dir) {
            error!(
                "Failed to remove temporary capture directory at {:?}: {e}",
                self.dir
            );
        }
    }
}

pub fn crop_color_image_to_rgba(
    image: &ColorImage,
    region: Rect,
    pixels_per_point: f32,
) -> Option<RgbaImage> {
    let img_w = image.width();
    let img_h = image.height();
    let min_x = (region.min.x * pixels_per_point).floor().max(0.0) as usize;
    let min_y = (region.min.y * pixels_per_point).floor().max(0.0) as usize;
    let max_x = (region.max.x * pixels_per_point)
        .ceil()
        .clamp(0.0, img_w as f32) as usize;
    let max_y = (region.max.y * pixels_per_point)
        .ceil()
        .clamp(0.0, img_h as f32) as usize;
    if max_x <= min_x || max_y <= min_y || min_x >= img_w || min_y >= img_h {
        return None;
    }
    let max_x = max_x.min(img_w);
    let max_y = max_y.min(img_h);

    let cropped = image.region_by_pixels([min_x, min_y], [max_x - min_x, max_y - min_y]);
    let mut bytes = Vec::with_capacity(cropped.pixels.len() * 4);
    for pixel in &cropped.pixels {
        bytes.extend_from_slice(&pixel.to_srgba_unmultiplied());
    }
    RgbaImage::from_raw(cropped.width() as u32, cropped.height() as u32, bytes)
}

pub fn copy_image_to_clipboard(image: &RgbaImage) -> Result<(), String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("failed to open clipboard: {e}"))?;
    clipboard
        .set_image(arboard::ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: image.as_raw().clone().into(),
        })
        .map_err(|e| format!("failed to copy image to clipboard: {e}"))?;
    Ok(())
}

fn clipboard_file_path(path: &Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path = canonical.to_string_lossy();
    // Windows canonicalize() prefixes paths with \\?\, which CF_HDROP cannot use.
    path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned()
}

pub fn copy_gif_file_to_clipboard(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use clipboard_win::{formats::FileList, Clipboard, Setter};

        let path_string = clipboard_file_path(path);
        // Keep the clipboard open for the write. Dropping the guard first
        // causes OSError(1418): Thread does not have a clipboard open.
        let _clip =
            Clipboard::new_attempts(10).map_err(|e| format!("failed to open clipboard: {e}"))?;
        FileList
            .write_clipboard(&[path_string])
            .map_err(|e| format!("failed to copy GIF to clipboard: {e}"))?;
        return Ok(());
    }

    #[cfg(not(windows))]
    {
        let _ = path;
        Err("copying GIF files to the clipboard is only supported on Windows".to_owned())
    }
}

pub fn copy_image_file_to_clipboard(path: &Path, image: &RgbaImage) -> Result<(), String> {
    copy_image_to_clipboard(image)?;
    info!("Screenshot copied to clipboard from {path:?}");
    Ok(())
}

pub fn copy_gif_to_clipboard(path: &Path) -> Result<(), String> {
    copy_gif_file_to_clipboard(path)?;
    info!("GIF copied to clipboard from {path:?}");
    Ok(())
}
