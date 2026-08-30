use crate::path::last_update_check_file;
use chrono::{DateTime, Utc};
use log::{error, info};
use octocrab::models::repos::Release;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
};

pub struct LatestReleaseInfo {
    pub update_check_time: DateTime<Utc>,
    pub new_release: Option<NewRelease>,
    // TODO: Move to UI state.
    pub should_show_update: bool,
    pub check_failed: bool,
}

pub struct NewRelease {
    pub tag: String,
    pub release_notes: Option<String>,
    pub download_url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateDownloadStatus {
    Idle,
    Downloading { tag: String },
    Completed { tag: String, path: PathBuf },
    Failed { message: String },
}

#[derive(Clone)]
pub struct UpdateDownload {
    status: Arc<Mutex<UpdateDownloadStatus>>,
}

impl Default for UpdateDownload {
    fn default() -> Self {
        Self {
            status: Arc::new(Mutex::new(UpdateDownloadStatus::Idle)),
        }
    }
}

impl UpdateDownload {
    pub fn status(&self) -> UpdateDownloadStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn start(&self, tag: String, url: String) {
        let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        match &*status {
            UpdateDownloadStatus::Downloading { tag: current } if current == &tag => return,
            UpdateDownloadStatus::Completed { tag: current, path } if current == &tag && path.exists() => {
                return;
            }
            _ => {}
        }

        if let Some(path) = update_download_path(&tag)
            && path.is_file()
        {
            *status = UpdateDownloadStatus::Completed {
                tag,
                path,
            };
            return;
        }

        *status = UpdateDownloadStatus::Downloading { tag: tag.clone() };
        drop(status);

        let status = Arc::clone(&self.status);
        thread::spawn(move || {
            let result = download_update(&tag, &url);
            let mut status = status.lock().unwrap_or_else(|e| e.into_inner());
            *status = match result {
                Ok(path) => {
                    info!("Downloaded update {tag} to {path:?}");
                    UpdateDownloadStatus::Completed { tag, path }
                }
                Err(message) => {
                    error!("Failed to download update {tag}: {message}");
                    UpdateDownloadStatus::Failed { message }
                }
            };
        });
    }

    pub fn start_from_release(&self, release: &NewRelease) {
        if let Some(url) = &release.download_url {
            self.start(release.tag.clone(), url.clone());
        }
    }
}

pub fn check_for_updates() -> LatestReleaseInfo {
    check_for_updates_inner(false)
}

/// Always query GitHub, ignoring the once-per-day cache.
pub fn check_for_updates_now() -> LatestReleaseInfo {
    check_for_updates_inner(true)
}

fn check_for_updates_inner(force: bool) -> LatestReleaseInfo {
    let last_update_check_file = last_update_check_file();

    let previous_update_check_time: Option<DateTime<Utc>> =
        std::fs::read_to_string(last_update_check_file)
            .unwrap_or_default()
            .parse()
            .ok();

    let update_check_time = Utc::now();

    // Only check for updates at most once per day unless this is a manual check.
    let start = std::time::Instant::now();
    let should_check_for_update =
        force || should_check_for_release(previous_update_check_time, update_check_time);

    let mut check_failed = false;
    let (new_release_tag, download_url) = if should_check_for_update {
        match get_latest_release() {
            Some(release) => {
                let url = windows_exe_download_url(&release);
                (Some(release.tag_name), url)
            }
            None => {
                check_failed = true;
                (None, None)
            }
        }
    } else {
        (None, None)
    };

    let current_tag = env!("CARGO_PKG_VERSION");
    let (should_show_update, new_release) = match new_release_tag {
        Some(new_tag) => {
            // Only generate release notes if there is a new update.
            let should_show_update = is_new_version(current_tag, &new_tag);
            let new_release = if should_show_update {
                let release_notes = get_release_notes(current_tag, &new_tag);
                Some(NewRelease {
                    tag: new_tag,
                    release_notes,
                    download_url,
                })
            } else {
                None
            };
            (should_show_update, new_release)
        }
        None => (false, None),
    };

    // TODO: Log instead.
    println!("Check for new release: {:?}", start.elapsed());

    LatestReleaseInfo {
        update_check_time,
        new_release,
        should_show_update,
        check_failed,
    }
}

fn is_new_version(current_tag: &str, new_tag: &str) -> bool {
    // Use proper version comparisons instead of string comparisons.
    let current_tag_version = match semver::Version::parse(current_tag) {
        Ok(v) => v,
        Err(e) => {
            error!("Error parsing current version {current_tag:?}: {e}");
            return false;
        }
    };
    let new_tag_version = match semver::Version::parse(new_tag) {
        Ok(v) => v,
        Err(e) => {
            error!("Error parsing new version {new_tag:?}: {e}");
            return false;
        }
    };

    new_tag_version > current_tag_version
}

fn should_check_for_release(
    previous_update_check_time: Option<DateTime<Utc>>,
    current_time: DateTime<Utc>,
) -> bool {
    if let Some(previous_update_check_time) = previous_update_check_time {
        // Check at most once per day.
        current_time.date_naive() > previous_update_check_time.date_naive()
    } else {
        true
    }
}

fn get_latest_release() -> Option<Release> {
    let rt = tokio::runtime::Runtime::new().ok()?;
    let _guard = rt.enter();
    rt.block_on(
        octocrab::instance()
            .repos("CrusherD2", "ssbh_editor")
            .releases()
            .get_latest(),
    )
    .inspect_err(|e| {
        error!("Failed to get latest GitHub release: {e}");
    })
    .ok()
}

fn get_release_notes(current_tag: &str, new_tag: &str) -> Option<String> {
    let changelog = get_changelog()
        .inspect_err(|e| {
            error!("Failed to download changelog: {e}");
        })
        .ok()?;

    // Find the sections after the current version.
    let start = changelog.find(&format!("## {new_tag}"))?;
    let end = changelog.find(&format!("## {current_tag}"))?;
    changelog.get(start..end).map(|s| s.to_string())
}

fn get_changelog() -> reqwest::Result<String> {
    let url = "https://raw.githubusercontent.com/CrusherD2/ssbh_editor/main/CHANGELOG.md";
    reqwest::blocking::get(url)?.text()
}

fn windows_exe_download_url(release: &Release) -> Option<String> {
    #[cfg(windows)]
    {
        release
            .assets
            .iter()
            .find(|asset| asset.name.eq_ignore_ascii_case("ssbh_editor.exe"))
            .map(|asset| asset.browser_download_url.to_string())
            .or_else(|| Some(release_asset_url(&release.tag_name, "ssbh_editor.exe")))
    }

    #[cfg(not(windows))]
    {
        let _ = release;
        None
    }
}

fn release_asset_url(tag: &str, file_name: &str) -> String {
    format!(
        "https://github.com/CrusherD2/ssbh_editor/releases/download/{tag}/{file_name}"
    )
}

fn update_download_path(tag: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.to_path_buf();
    Some(dir.join(format!("ssbh_editor_{tag}.exe")))
}

fn download_update(tag: &str, url: &str) -> Result<PathBuf, String> {
    let path = update_download_path(tag).ok_or_else(|| {
        "Couldn't determine where to save the update next to this program.".to_owned()
    })?;

    if path.is_file() {
        return Ok(path);
    }

    let exe_error = match try_download_exe(url, &path) {
        Ok(()) => return Ok(path),
        Err(message) => message,
    };

    #[cfg(windows)]
    {
        let zip_url = release_asset_url(tag, "ssbh_editor_win_x64.zip");
        if url != zip_url {
            let zip_path = path.with_extension("zip");
            match try_download_exe(&zip_url, &zip_path) {
                Ok(()) => match extract_exe_from_zip(&zip_path, &path) {
                    Ok(()) => {
                        let _ = std::fs::remove_file(&zip_path);
                        return Ok(path);
                    }
                    Err(message) => {
                        let _ = std::fs::remove_file(&zip_path);
                        return Err(message);
                    }
                },
                Err(zip_error) => {
                    return Err(format_download_error(&exe_error, Some(&zip_error)));
                }
            }
        }
    }

    Err(format_download_error(&exe_error, None))
}

fn try_download_exe(url: &str, path: &Path) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("ssbh_editor/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("Failed to create download client: {e}"))?;
    let response = client
        .get(url)
        .send()
        .map_err(|e| format!("Failed to download update: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Failed to download update: HTTP {}",
            response.status()
        ));
    }

    let bytes = response
        .bytes()
        .map_err(|e| format!("Failed to read update download: {e}"))?;
    std::fs::write(path, bytes).map_err(|e| format!("Failed to save update to {path:?}: {e}"))?;
    Ok(())
}

fn format_download_error(primary: &str, secondary: Option<&str>) -> String {
    let mut message = if primary.contains("HTTP 404") {
        "The release files are still uploading. Wait a few minutes and try again.".to_owned()
    } else {
        primary.to_owned()
    };

    if let Some(secondary) = secondary {
        if secondary.contains("HTTP 404") {
            message.push_str(" The zip download is not available yet either.");
        } else {
            message.push_str(&format!(" Also tried the zip download: {secondary}"));
        }
    }

    message
}

#[cfg(windows)]
fn extract_exe_from_zip(zip_path: &Path, dest_exe: &Path) -> Result<(), String> {
    let parent = zip_path
        .parent()
        .ok_or_else(|| "Couldn't determine where to extract the update.".to_owned())?;
    let extract_dir = parent.join(format!("ssbh_editor_extract_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&extract_dir);

    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
Expand-Archive -LiteralPath '{zip}' -DestinationPath '{extract_dir}' -Force
"#,
        zip = escape_powershell_single_quoted_path(zip_path),
        extract_dir = escape_powershell_single_quoted_path(&extract_dir),
    );
    let status = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .status()
        .map_err(|e| format!("Failed to extract update zip: {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_dir_all(&extract_dir);
        return Err("Failed to extract update zip.".to_owned());
    }

    let extracted_exe = extract_dir.join("ssbh_editor.exe");
    if !extracted_exe.is_file() {
        let _ = std::fs::remove_dir_all(&extract_dir);
        return Err("The downloaded zip did not contain ssbh_editor.exe.".to_owned());
    }

    if dest_exe.is_file() {
        std::fs::remove_file(dest_exe)
            .map_err(|e| format!("Failed to replace existing update file: {e}"))?;
    }
    std::fs::rename(&extracted_exe, dest_exe)
        .map_err(|e| format!("Failed to move extracted update into place: {e}"))?;
    let _ = std::fs::remove_dir_all(&extract_dir);
    Ok(())
}

#[cfg(not(windows))]
fn extract_exe_from_zip(_zip_path: &Path, _dest_exe: &Path) -> Result<(), String> {
    Err("Zip update extraction is only supported on Windows.".to_owned())
}

/// Replace the running program with a downloaded update and relaunch it.
///
/// On Windows this writes a short PowerShell script, starts it, and expects the
/// caller to exit so the script can swap the executables.
pub fn install_downloaded_update(downloaded_path: &Path) -> Result<(), String> {
    if !downloaded_path.is_file() {
        return Err(format!(
            "Couldn't find the downloaded update at {}.",
            downloaded_path.display()
        ));
    }

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Couldn't find the current program: {e}"))?;

    #[cfg(windows)]
    {
        install_downloaded_update_windows(&current_exe, downloaded_path)
    }

    #[cfg(not(windows))]
    {
        let _ = (current_exe, downloaded_path);
        Err("Installing updates in place is only supported on Windows.".to_owned())
    }
}

#[cfg(windows)]
fn install_downloaded_update_windows(current_exe: &Path, downloaded_path: &Path) -> Result<(), String> {
    let parent = current_exe
        .parent()
        .ok_or_else(|| "Couldn't determine where the current program is installed.".to_owned())?;
    let script_path = parent.join(format!("ssbh_editor_install_{}.ps1", std::process::id()));
    let pid = std::process::id();

    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$pidToWait = {pid}
while (Get-Process -Id $pidToWait -ErrorAction SilentlyContinue) {{
    Start-Sleep -Milliseconds 300
}}
$target = '{target}'
$source = '{source}'
if (Test-Path -LiteralPath $target) {{
    Remove-Item -LiteralPath $target -Force
}}
Move-Item -LiteralPath $source -Destination $target -Force
Start-Process -FilePath $target
Remove-Item -LiteralPath '{script}' -Force
"#,
        pid = pid,
        target = escape_powershell_single_quoted_path(current_exe),
        source = escape_powershell_single_quoted_path(downloaded_path),
        script = escape_powershell_single_quoted_path(&script_path),
    );

    std::fs::write(&script_path, script)
        .map_err(|e| format!("Failed to create update installer script: {e}"))?;

    std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .spawn()
        .map_err(|e| format!("Failed to start update installer: {e}"))?;

    Ok(())
}

#[cfg(windows)]
fn escape_powershell_single_quoted_path(path: &Path) -> String {
    path.display().to_string().replace('\'', "''")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_release_version_comparison() {
        assert!(!is_new_version("0.10.10", "0.10.9"));
        assert!(!is_new_version("0.11.1", "0.9.2"));
        assert!(is_new_version("0.10.9", "0.10.10"));
        assert!(is_new_version("0.9.2", "0.11.1"));
        assert!(is_new_version("0.0.1", "0.1.0"));
    }
}
