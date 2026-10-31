use crate::AnimationState;
use crate::app::SsbhApp;
use crate::mod_config::{
    SlotFileResolver, effective_file_names, find_mod_root, load_mod_config,
    load_model_folder_with_config,
};
use crate::model_folder::{AltInfo, FileChanged, ModelFolderState};
use egui::{RichText, ScrollArea, Ui};
use ssbh_wgpu::{ModelFolder, swing::SwingPrc};
use std::path::{Path, PathBuf};

fn alt_folder_display_name(folder_path: &Path) -> String {
    // Get enough components to differentiate folder paths.
    // fighter/ganon/model/body/c104 -> ganon/model/body/c104
    let path = folder_path
        .components()
        .rev()
        .take(4)
        .fold(PathBuf::new(), |acc, x| Path::new(&x).join(acc));
    path.to_string_lossy().to_string()
}

pub fn alts_list(app: &mut SsbhApp, ui: &mut Ui) {
    if app.models.is_empty() {
        ui.label("No model folders loaded.");
        return;
    }

    let model_indices: Vec<usize> = app
        .models
        .iter()
        .enumerate()
        .filter(|(_, model)| model.is_model_folder())
        .map(|(i, _)| i)
        .collect();

    if model_indices.is_empty() {
        ui.label("No model folders loaded. Please load a model folder first.");
        return;
    }

    ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            for folder_index in model_indices {
                let folder_path = app.models[folder_index].folder_path.clone();
                let base_alt_name = extract_alt_name(&folder_path);

                if app.models[folder_index].alt_preview.base_alt_name.is_none() {
                    app.models[folder_index].alt_preview.base_alt_name = base_alt_name.clone();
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

                let previewing_other_alt = app.models[folder_index]
                    .alt_preview
                    .selected_alt
                    .as_ref()
                    .is_some_and(|selected| Some(selected) != base_alt_name.as_ref());

                if previewing_other_alt && ui.button("Return to Base").clicked() {
                    let snapshot = snapshot_animation(&app.animation_state);
                    let model = &mut app.models[folder_index];
                    model.alt_preview.selected_alt = model.alt_preview.base_alt_name.clone();
                    restore_base_files(model);
                    restore_animation(&mut app.animation_state, snapshot);
                    app.animation_state.should_update_animations = true;
                    app.should_update_thumbnails = true;
                    app.should_validate_models = true;
                    app.render_actions
                        .push_back(crate::app::RenderAction::Model(
                            crate::app::RenderModelAction::Update(folder_index),
                        ));
                }

                ui.add_space(8.0);
                if ui
                    .button("🔍 Look for Recolors")
                    .on_hover_text(
                        "Search sibling folders. Uses config.json shared files when present. Selecting an alt loads that slot's matching files for editing and Save.",
                    )
                    .clicked()
                {
                    if let Some(base_name) = &base_alt_name {
                        let alts = find_alts(&folder_path, base_name);
                        app.models[folder_index].alt_preview.found_alts = alts;
                    }
                }

                let found_alts = app.models[folder_index].alt_preview.found_alts.clone();
                if found_alts.is_empty() {
                    ui.label("No alts found. Click 'Look for Recolors' to search.");
                    continue;
                }

                if let Some(selected_alt) =
                    app.models[folder_index].alt_preview.selected_alt.clone()
                {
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

                let mut selected_alt = None;
                for alt in &found_alts {
                    ui.horizontal(|ui| {
                        let is_selected = app.models[folder_index]
                            .alt_preview
                            .selected_alt
                            .as_ref()
                            == Some(&alt.name);
                        if ui.selectable_label(is_selected, &alt.name).clicked() {
                            selected_alt = Some(alt.clone());
                        }
                        ui.label(format!("({} files)", alt.matching_files.len()));
                    });
                }

                if let Some(alt) = selected_alt {
                    let snapshot = snapshot_animation(&app.animation_state);
                    let model = &mut app.models[folder_index];
                    model.alt_preview.selected_alt = Some(alt.name.clone());
                    apply_alt_files(model, &alt);
                    restore_animation(&mut app.animation_state, snapshot);
                    app.animation_state.should_update_animations = true;
                    app.should_update_thumbnails = true;
                    app.should_validate_models = true;
                    app.render_actions
                        .push_back(crate::app::RenderAction::Model(
                            crate::app::RenderModelAction::Update(folder_index),
                        ));
                }
            }
        });
}

pub fn extract_alt_name(folder_path: &Path) -> Option<String> {
    folder_path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|s| s.to_string())
}

fn find_alts(base_folder_path: &Path, base_alt_name: &str) -> Vec<AltInfo> {
    let mut alts = Vec::new();
    let mod_root = find_mod_root(base_folder_path);
    let config = mod_root.as_ref().and_then(|root| load_mod_config(root));

    let matching_files = list_effective_shared_files(
        base_folder_path,
        base_folder_path,
        mod_root.as_deref(),
        config.as_ref(),
    );
    if !matching_files.is_empty() {
        alts.push(AltInfo {
            name: base_alt_name.to_string(),
            path: base_folder_path.to_path_buf(),
            matching_files,
        });
    }

    if let Some(parent_dir) = base_folder_path.parent()
        && let Ok(entries) = std::fs::read_dir(parent_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }

            let Some(alt_name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string)
            else {
                continue;
            };

            if alt_name == base_alt_name || alt_name.ends_with(".marker") {
                continue;
            }

            let matching_files = list_effective_shared_files(
                base_folder_path,
                &path,
                mod_root.as_deref(),
                config.as_ref(),
            );
            if !matching_files.is_empty() {
                alts.push(AltInfo {
                    name: alt_name,
                    path,
                    matching_files,
                });
            }
        }
    }

    alts.sort_by(|a, b| a.name.cmp(&b.name));
    alts
}

fn list_effective_shared_files(
    base_path: &Path,
    alt_path: &Path,
    mod_root: Option<&Path>,
    config: Option<&crate::mod_config::ModConfig>,
) -> Vec<String> {
    let base_names = effective_file_names(base_path, mod_root, config);
    let alt_names = effective_file_names(alt_path, mod_root, config);
    let mut matching_files: Vec<_> = base_names.intersection(&alt_names).cloned().collect();
    matching_files.sort();
    matching_files
}

fn slot_resolver<'a>(
    mod_root: Option<&'a Path>,
    config: Option<&'a crate::mod_config::ModConfig>,
    folder_path: &Path,
) -> Option<SlotFileResolver> {
    let mod_root = mod_root?;
    let config = config?;
    SlotFileResolver::new(mod_root, folder_path, config)
}

fn apply_alt_files(model: &mut ModelFolderState, alt: &AltInfo) {
    let translation = model.model_translation;
    let rotation = model.model_rotation;
    let scale = model.model_scale;
    let base_folder = model.folder_path.clone();
    let mod_root = find_mod_root(&base_folder);
    let config = mod_root.as_ref().and_then(|root| load_mod_config(root));
    let base_resolver = slot_resolver(mod_root.as_deref(), config.as_ref(), &base_folder);
    let alt_resolver = slot_resolver(mod_root.as_deref(), config.as_ref(), &alt.path);

    let alt_model = load_model_folder_with_config(&alt.path, alt_resolver.as_ref());
    load_preview_folder(model, &base_folder, base_resolver.as_ref());
    model.alt_preview.overlaid_save_folders.clear();

    let saving_to_alt = alt.path != base_folder;

    for file_name in &alt.matching_files {
        let Some(alt_path) = resolve_slot_file(&alt.path, alt_resolver.as_ref(), file_name) else {
            continue;
        };
        let differs_from_base = resolve_slot_file(&base_folder, base_resolver.as_ref(), file_name)
            .map(|base_path| !files_are_identical(&base_path, &alt_path))
            .unwrap_or(true);

        if saving_to_alt {
            // Previewing another slot: editors and Save always target that alt's files,
            // even when the bytes currently match the base.
            model
                .alt_preview
                .overlaid_save_folders
                .insert(file_name.clone(), alt.path.clone());
            copy_model_file(&mut model.model, &alt_model, file_name);
            if differs_from_base {
                mark_file_changed(&mut model.changed, &model.model, file_name);
            }
        } else if differs_from_base {
            copy_model_file(&mut model.model, &alt_model, file_name);
            mark_file_changed(&mut model.changed, &model.model, file_name);
        }
    }

    let base_swing = resolve_slot_file(&base_folder, base_resolver.as_ref(), "swing.prc")
        .unwrap_or_else(|| base_folder.join("swing.prc"));
    let alt_swing = resolve_slot_file(&alt.path, alt_resolver.as_ref(), "swing.prc")
        .unwrap_or_else(|| alt.path.join("swing.prc"));
    if alt_swing.is_file() && !files_are_identical(&base_swing, &alt_swing) {
        model.swing_prc = SwingPrc::from_file(&alt_swing);
    }

    model.model_translation = translation;
    model.model_rotation = rotation;
    model.model_scale = scale;
}

fn restore_base_files(model: &mut ModelFolderState) {
    let translation = model.model_translation;
    let rotation = model.model_rotation;
    let scale = model.model_scale;
    let base_folder = model.folder_path.clone();
    let mod_root = find_mod_root(&base_folder);
    let config = mod_root.as_ref().and_then(|root| load_mod_config(root));
    let base_resolver = slot_resolver(mod_root.as_deref(), config.as_ref(), &base_folder);

    load_preview_folder(model, &base_folder, base_resolver.as_ref());
    model.alt_preview.overlaid_save_folders.clear();

    model.model_translation = translation;
    model.model_rotation = rotation;
    model.model_scale = scale;
}

fn load_preview_folder(
    model: &mut ModelFolderState,
    path: &Path,
    resolver: Option<&SlotFileResolver>,
) {
    model.model = load_model_folder_with_config(path, resolver);
    model.swing_prc = resolver
        .and_then(|resolver| resolver.resolve_file("swing.prc"))
        .and_then(|path| SwingPrc::from_file(path))
        .or_else(|| SwingPrc::from_file(path.join("swing.prc")));
    model.changed = FileChanged::from_model(&model.model);
    model.thumbnails.clear();
}

fn resolve_slot_file(
    folder: &Path,
    resolver: Option<&SlotFileResolver>,
    file_name: &str,
) -> Option<PathBuf> {
    if let Some(resolver) = resolver {
        resolver.resolve_file(file_name)
    } else {
        let local = folder.join(file_name);
        local.is_file().then_some(local)
    }
}

fn files_are_identical(path_a: &Path, path_b: &Path) -> bool {
    match (std::fs::read(path_a), std::fs::read(path_b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn copy_model_file(merged: &mut ModelFolder, alt: &ModelFolder, file_name: &str) {
    macro_rules! try_copy {
        ($field:ident) => {
            if let Some(entry) = alt.$field.iter().find(|(name, _)| name == file_name) {
                if let Some(index) = merged.$field.iter().position(|(name, _)| name == file_name) {
                    merged.$field[index] = (entry.0.clone(), entry.1.clone());
                } else {
                    merged.$field.push((entry.0.clone(), entry.1.clone()));
                }
                return;
            }
        };
    }

    try_copy!(meshes);
    try_copy!(meshexes);
    try_copy!(skels);
    try_copy!(matls);
    try_copy!(modls);
    try_copy!(anims);
    try_copy!(adjs);
    try_copy!(hlpbs);
    try_copy!(nutexbs);
}

fn mark_file_changed(changed: &mut FileChanged, model: &ModelFolder, file_name: &str) {
    macro_rules! try_mark {
        ($field:ident) => {
            if let Some(index) = model.$field.iter().position(|(name, _)| name == file_name) {
                if let Some(slot) = changed.$field.get_mut(index) {
                    *slot = true;
                }
                return;
            }
        };
    }

    try_mark!(meshes);
    try_mark!(meshexes);
    try_mark!(skels);
    try_mark!(matls);
    try_mark!(modls);
    try_mark!(anims);
    try_mark!(adjs);
    try_mark!(hlpbs);
    try_mark!(nutexbs);
}

struct AnimSnapshot {
    current_frame: f32,
    is_playing: bool,
    should_loop: bool,
    whole_frames: bool,
    playback_speed: f32,
    selected_folder: usize,
    selected_slot: usize,
    animations: Vec<Vec<crate::AnimationSlot>>,
}

fn snapshot_animation(animation_state: &AnimationState) -> AnimSnapshot {
    AnimSnapshot {
        current_frame: animation_state.current_frame,
        is_playing: animation_state.is_playing,
        should_loop: animation_state.should_loop,
        whole_frames: animation_state.whole_frames,
        playback_speed: animation_state.playback_speed,
        selected_folder: animation_state.selected_folder,
        selected_slot: animation_state.selected_slot,
        animations: animation_state.animations.clone(),
    }
}

fn restore_animation(animation_state: &mut AnimationState, snapshot: AnimSnapshot) {
    animation_state.current_frame = snapshot.current_frame;
    animation_state.is_playing = snapshot.is_playing;
    animation_state.should_loop = snapshot.should_loop;
    animation_state.whole_frames = snapshot.whole_frames;
    animation_state.playback_speed = snapshot.playback_speed;
    animation_state.selected_folder = snapshot.selected_folder;
    animation_state.selected_slot = snapshot.selected_slot;
    animation_state.animations = snapshot.animations;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_identical_compares_contents() {
        let temp_dir = std::env::temp_dir().join("ssbh_editor_alts_test");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let file_a = temp_dir.join("a.txt");
        let file_b = temp_dir.join("b.txt");
        let file_c = temp_dir.join("c.txt");

        std::fs::write(&file_a, b"same").unwrap();
        std::fs::write(&file_b, b"same").unwrap();
        std::fs::write(&file_c, b"different").unwrap();

        assert!(files_are_identical(&file_a, &file_b));
        assert!(!files_are_identical(&file_a, &file_c));
        assert!(!files_are_identical(&file_a, &temp_dir.join("missing.txt")));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
