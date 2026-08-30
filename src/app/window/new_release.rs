use egui::{Context, ScrollArea, Window};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

use crate::{
    horizontal_separator_empty,
    update::{
        install_downloaded_update, LatestReleaseInfo, UpdateDownload, UpdateDownloadStatus,
    },
};

pub fn new_release_window(
    ctx: &Context,
    release_info: &mut LatestReleaseInfo,
    cache: &mut CommonMarkCache,
    download: &UpdateDownload,
) -> bool {
    let mut refresh = false;

    // The show update flag will be permanently false once closed.
    if let Some(new_release) = &release_info.new_release {
        let status = download.status();
        let mut install_error = None;
        if matches!(status, UpdateDownloadStatus::Downloading { .. }) {
            ctx.request_repaint();
        }

        Window::new("New Release Available")
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .resizable(false)
            .collapsible(false)
            .open(&mut release_info.should_show_update)
            .show(ctx, |ui| {
                ui.label("A new release of SSBH Editor is available!");
                ui.label(format!(
                    "The latest version is {}. The current version is {}.",
                    new_release.tag,
                    env!("CARGO_PKG_VERSION")
                ));

                ui.add_space(8.0);
                match &status {
                    UpdateDownloadStatus::Downloading { .. } => {
                        ui.label("Downloading update...");
                    }
                    UpdateDownloadStatus::Completed { path, .. } => {
                        ui.label("Update downloaded.");
                        ui.monospace(path.display().to_string());
                        ui.horizontal(|ui| {
                            if ui.button("Install Update").clicked() {
                                match install_downloaded_update(path) {
                                    Ok(()) => {
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                    Err(message) => install_error = Some(message),
                                }
                            }
                            if ui.button("Open Folder").clicked()
                                && let Some(folder) = path.parent()
                                && let Err(e) = open::that(folder)
                            {
                                log::error!("Failed to open {folder:?}: {e}");
                            }
                        });
                        ui.label(
                            "Install Update replaces the current program and relaunches it. \
                             SSBH Editor will close first.",
                        );
                    }
                    UpdateDownloadStatus::Failed { message } => {
                        ui.label(message);
                        if new_release.download_url.is_some() && ui.button("Try Again").clicked()
                        {
                            download.start_from_release(new_release);
                        }
                    }
                    UpdateDownloadStatus::Idle => {
                        ui.horizontal(|ui| {
                            if new_release.download_url.is_some() {
                                if ui.button("Download Update").clicked() {
                                    download.start_from_release(new_release);
                                }
                            } else {
                                ui.add_enabled(false, egui::Button::new("Download Update"))
                                    .on_hover_text(
                                        "No Windows download is available for this release.",
                                    );
                            }
                            if ui.button("Check Again").clicked() {
                                refresh = true;
                            }
                        });
                        if new_release.download_url.is_some() {
                            ui.label(
                                "If the download fails, the release files may still be uploading. \
                                 Wait a few minutes and click Check Again.",
                            );
                        }
                    }
                }

                ui.add_space(4.0);
                ui.label("You can also download the new version from here:");
                let release_link = "https://github.com/CrusherD2/ssbh_editor/releases";
                if ui.hyperlink(release_link).clicked()
                    && let Err(e) = open::that(release_link)
                {
                    log::error!("Failed to open {release_link}: {e}");
                }
                horizontal_separator_empty(ui);

                ScrollArea::vertical().show(ui, |ui| {
                    if let Some(release_notes) = &new_release.release_notes {
                        CommonMarkViewer::new().show(ui, cache, release_notes);
                    }
                });

                if let Some(message) = install_error {
                    ui.colored_label(egui::Color32::RED, message);
                }
            });
    }

    refresh
}

pub fn update_status_window(ctx: &Context, message: &mut Option<String>) {
    let Some(text) = message.clone() else {
        return;
    };

    let mut open = true;
    let mut close = false;
    Window::new("Check for Updates")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .resizable(false)
        .collapsible(false)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(text);
            ui.add_space(8.0);
            if ui.button("OK").clicked() {
                close = true;
            }
        });

    if !open || close {
        *message = None;
    }
}
