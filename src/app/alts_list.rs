use crate::app::SsbhApp;
use crate::model_folder::ModelFolderState;
use egui::{RichText, ScrollArea, Ui};
use ssbh_wgpu::ModelFolder;
use std::path::{Path, PathBuf};

fn alt_folder_display_name(folder_path: &Path) -> String {
    // Get enough components to differentiate folder paths.
    // fighter/ganon/model/body/c104 -> ganon/model/body/c104
    let path = folder_path
        .components()
        .rev()
        .take(4)
        .fold(PathBuf::new(), |acc, x| Path::new(&x).join(acc));
    let path = path.to_string_lossy();
    path.to_string()
}

pub struct AltState {
    pub found_alts: Vec<AltInfo>,
    pub selected_alt: Option<String>,
    pub base_alt_name: Option<String>,
}

#[derive(Clone)]
pub struct AltInfo {
    pub name: String,
    pub path: PathBuf,
    pub matching_files: Vec<String>,
    pub base_alt_name: Option<String>,
}

impl Default for AltState {
    fn default() -> Self {
        Self {
            found_alts: Vec::new(),
            selected_alt: None,
            base_alt_name: None,
        }
    }
}

pub fn alts_list(app: &mut SsbhApp, ui: &mut Ui) {
    if app.models.is_empty() {
        ui.label("No model folders loaded.");
        return;
    }

    // Filter for model folders only (folders that contain model files)
    let model_folders: Vec<_> = app
        .models
        .iter_mut()
        .enumerate()
        .filter(|(_, model)| model.is_model_folder())
        .collect();

    if model_folders.is_empty() {
        ui.label("No model folders loaded. Please load a model folder first.");
        return;
    }

    ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            for (folder_index, model) in model_folders {
                let folder_path = model.folder_path.clone();
                let base_alt_name = extract_alt_name(&folder_path);

                // Per-folder alt state (reuse global for now, could be per-folder if needed)
                if app.ui_state.alt_state.base_alt_name.is_none() {
                    app.ui_state.alt_state.base_alt_name = base_alt_name.clone();
                }

                ui.separator();
                ui.label(
                    RichText::new(format!(
                        "Recolors for: {}",
                        alt_folder_display_name(&folder_path)
                    ))
                    .heading(),
                );
                ui.horizontal(|ui| {
                    ui.label("Base Alt:");
                    if let Some(base_name) = &base_alt_name {
                        ui.label(RichText::new(base_name).strong());
                    }
                });
                if app.ui_state.alt_state.selected_alt.is_some() {
                    if ui.button("Return to Base").clicked() {
                        // Preserve current animation state
                        let current_frame = app.animation_state.current_frame;
                        let is_playing = app.animation_state.is_playing;
                        let should_loop = app.animation_state.should_loop;
                        let whole_frames = app.animation_state.whole_frames;
                        let playback_speed = app.animation_state.playback_speed;
                        let selected_folder = app.animation_state.selected_folder;
                        let selected_slot = app.animation_state.selected_slot;
                        let animations = app.animation_state.animations.clone();

                        app.ui_state.alt_state.selected_alt = None;
                        model.reload();

                        // Restore animation state
                        app.animation_state.current_frame = current_frame;
                        app.animation_state.is_playing = is_playing;
                        app.animation_state.should_loop = should_loop;
                        app.animation_state.whole_frames = whole_frames;
                        app.animation_state.playback_speed = playback_speed;
                        app.animation_state.selected_folder = selected_folder;
                        app.animation_state.selected_slot = selected_slot;
                        app.animation_state.animations = animations;

                        // Trigger animation update to ensure the model stays in the current pose
                        app.animation_state.should_update_animations = true;

                        app.render_actions
                            .push_back(crate::app::RenderAction::Model(
                                crate::app::RenderModelAction::Update(folder_index),
                            ));
                    }
                }
                ui.add_space(8.0);
                if ui.button("🔍 Look for Recolors").clicked() {
                    if let Some(base_name) = &base_alt_name {
                        let alts = find_alts(&folder_path, base_name);
                        app.ui_state.alt_state.found_alts = alts;
                    }
                }
                if !app.ui_state.alt_state.found_alts.is_empty() {
                    if let Some(selected_alt) = &app.ui_state.alt_state.selected_alt {
                        ui.horizontal(|ui| {
                            ui.label("Currently selected:");
                            ui.label(
                                RichText::new(selected_alt)
                                    .strong()
                                    .color(egui::Color32::from_rgb(0, 255, 0)),
                            );
                        });
                        ui.separator();
                    }
                    let mut selected_alt_name = None;
                    for alt in &app.ui_state.alt_state.found_alts {
                        ui.horizontal(|ui| {
                            let is_selected =
                                app.ui_state.alt_state.selected_alt.as_ref() == Some(&alt.name);
                            if ui.selectable_label(is_selected, &alt.name).clicked() {
                                selected_alt_name = Some(alt.clone());
                            }
                            ui.label(format!("({} files)", alt.matching_files.len()));
                        });
                    }
                    if let Some(alt) = selected_alt_name {
                        app.ui_state.alt_state.selected_alt = Some(alt.name.clone());
                        apply_alt_files(
                            model,
                            &alt,
                            &mut app.animation_state,
                            &mut app.should_update_thumbnails,
                        );
                        app.render_actions
                            .push_back(crate::app::RenderAction::Model(
                                crate::app::RenderModelAction::Update(folder_index),
                            ));
                    }
                } else {
                    ui.label("No alts found. Click 'Look for Recolors' to search.");
                }
            }
        });
}

pub fn extract_alt_name(folder_path: &Path) -> Option<String> {
    // Extract the alt name from the folder path
    // Example: "C:\Users\Cesar\AppData\Roaming\suyu\sdmc\ultimate\mods\(Moveset) Z Broly\fighter\ganon\model\body\c104"
    // Should extract "c104"
    folder_path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|s| s.to_string())
}

fn find_alts(base_folder_path: &Path, base_alt_name: &str) -> Vec<AltInfo> {
    let mut alts = Vec::new();

    // Add the base alt itself first
    let base_alt_path = base_folder_path.to_path_buf();
    let matching_files = find_matching_files(base_folder_path, &base_alt_path);
    if !matching_files.is_empty() {
        alts.push(AltInfo {
            name: base_alt_name.to_string(),
            path: base_alt_path,
            matching_files,
            base_alt_name: Some(base_alt_name.to_string()),
        });
    }

    // Get the parent directory (the body folder)
    if let Some(parent_dir) = base_folder_path.parent() {
        if let Ok(entries) = std::fs::read_dir(parent_dir) {
            for entry in entries {
                if let Ok(entry) = entry {
                    let path = entry.path();

                    // Skip if it's not a directory or if it's the base alt (already added)
                    if !path.is_dir() || path.file_name().unwrap_or_default() == base_alt_name {
                        continue;
                    }

                    let alt_name = if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        name.to_string()
                    } else {
                        continue;
                    };

                    // Skip .marker files
                    if alt_name.ends_with(".marker") {
                        continue;
                    }

                    // Find matching files between the base alt and this alt
                    let matching_files = find_matching_files(base_folder_path, &path);

                    if !matching_files.is_empty() {
                        alts.push(AltInfo {
                            name: alt_name,
                            path,
                            matching_files,
                            base_alt_name: Some(base_alt_name.to_string()),
                        });
                    }
                }
            }
        }
    }

    alts
}

fn find_matching_files(base_path: &Path, alt_path: &Path) -> Vec<String> {
    let mut matching_files = Vec::new();

    // Get all files in the base path
    if let Ok(base_entries) = std::fs::read_dir(base_path) {
        for base_entry in base_entries {
            if let Ok(base_entry) = base_entry {
                let base_file_path = base_entry.path();

                if base_file_path.is_file() {
                    if let Some(file_name) = base_file_path.file_name() {
                        let alt_file_path = alt_path.join(file_name);

                        if alt_file_path.exists() && alt_file_path.is_file() {
                            if let Some(name_str) = file_name.to_str() {
                                // Only include .nutexb files
                                if name_str.ends_with(".nutexb") {
                                    matching_files.push(name_str.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    matching_files
}

pub fn apply_alt_files(
    model: &mut ModelFolderState,
    alt: &AltInfo,
    animation_state: &mut crate::AnimationState,
    should_update_thumbnails: &mut bool,
) {
    // Preserve current animation state
    let current_frame = animation_state.current_frame;
    let is_playing = animation_state.is_playing;
    let should_loop = animation_state.should_loop;
    let whole_frames = animation_state.whole_frames;
    let playback_speed = animation_state.playback_speed;
    let selected_folder = animation_state.selected_folder;
    let selected_slot = animation_state.selected_slot;
    let animations = animation_state.animations.clone();

    // Load the alt folder to get its files
    let alt_model = ModelFolder::load_folder(&alt.path);

    // Get the base alt path from the current model's folder path
    let base_alt_path = if let Some(base_alt_name) = &alt.base_alt_name {
        model.folder_path.parent().unwrap().join(base_alt_name)
    } else {
        // Fallback to current path if no base alt name
        model.folder_path.clone()
    };

    // Load the base alt folder to get its files
    let base_model = ModelFolder::load_folder(&base_alt_path);

    // Get all .nutexb files in the current model
    let current_nutexb_files: Vec<String> = model
        .model
        .nutexbs
        .iter()
        .map(|(name, _)| name.clone())
        .collect();

    // Replace matching .nutexb files in the model with files from the alt
    for file_name in &alt.matching_files {
        // Only replace .nutexb files
        if file_name.ends_with(".nutexb") {
            if let Some((_, alt_nutexb)) =
                alt_model.nutexbs.iter().find(|(name, _)| name == file_name)
            {
                if let Some((_, model_nutexb)) = model
                    .model
                    .nutexbs
                    .iter_mut()
                    .find(|(name, _)| name == file_name)
                {
                    *model_nutexb = alt_nutexb.clone();
                }
            }
        }
    }

    // Revert any .nutexb files that aren't in the new alt back to the base alt
    for file_name in &current_nutexb_files {
        if file_name.ends_with(".nutexb") && !alt.matching_files.contains(file_name) {
            if let Some((_, base_nutexb)) = base_model
                .nutexbs
                .iter()
                .find(|(name, _)| name == file_name)
            {
                if let Some((_, model_nutexb)) = model
                    .model
                    .nutexbs
                    .iter_mut()
                    .find(|(name, _)| name == file_name)
                {
                    *model_nutexb = base_nutexb.clone();
                }
            }
        }
    }

    // Mark the model as changed to trigger revalidation and re-rendering
    model.changed = crate::model_folder::FileChanged::from_model(&model.model);

    // Clear existing thumbnails for the changed files so they'll be regenerated
    for file_name in &alt.matching_files {
        if file_name.ends_with(".nutexb") {
            // Remove the thumbnail for this file so it gets regenerated
            model.thumbnails.retain(|(name, _, _)| name != file_name);
        }
    }

    // Restore animation state
    animation_state.current_frame = current_frame;
    animation_state.is_playing = is_playing;
    animation_state.should_loop = should_loop;
    animation_state.whole_frames = whole_frames;
    animation_state.playback_speed = playback_speed;
    animation_state.selected_folder = selected_folder;
    animation_state.selected_slot = selected_slot;
    animation_state.animations = animations;

    // Trigger animation update to ensure the model stays in the current pose
    animation_state.should_update_animations = true;

    // Trigger thumbnail updates for the changed files
    *should_update_thumbnails = true;

    println!("Applied alt files: {:?}", alt.matching_files);
}
