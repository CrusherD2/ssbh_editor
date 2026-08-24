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
