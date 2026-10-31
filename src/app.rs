use crate::{
    AnimationIndex, AnimationSlot, AnimationState, CameraState, FileResult, RenderState,
    SwingState, ThrownLinkState, Thumbnail,
    app::{
        anim_list::anim_list,
        animation_bar::{AnimationBarAction, display_animation_bar},
        file_list::show_folder_files,
        icon::{error_icon, warning_icon},
        menu::menu_bar,
        rendering::calculate_mvp,
        shortcut::format_shortcut,
        swing_list::swing_list,
        window::*,
    },
    capture::{
        GifRecordingState, GifRecordingTick, render_animation_to_gif,
        render_animation_to_image_sequence, render_screenshot, save_region_screenshot_to_clipboard,
        save_screenshot_to_clipboard,
    },
    clipboard::{
        CLIPBOARD_CAPTURE_HEIGHT, CLIPBOARD_CAPTURE_WIDTH, GIF_CAPTURE_HEIGHT, GIF_CAPTURE_WIDTH,
        TempCaptureStorage,
    },
    editors::{
        Editor,
        matl::{matl_editor, preset_editor},
        nutexb::{
            combine_lightness, lightness_preview_rgba8, nutexb_viewer,
            render_settings_with_lightness,
        },
    },
    load_model,
    log::AppLogger,
    model_folder::ModelFolderState,
    path::{folder_display_name, folder_editor_title, last_update_check_file},
    preferences::AppPreferences,
    thumbnail::generate_model_thumbnails,
    update::{LatestReleaseInfo, UpdateDownload},
    update_color_theme,
    widgets::*,
};
use egui::{
    Button, CentralPanel, CollapsingHeader, Context, Panel, Response, RichText, ScrollArea, Ui,
    collapsing_header::CollapsingState,
};
use egui_commonmark::CommonMarkCache;
use egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};
use log::error;
use rfd::FileDialog;
use ssbh_data::prelude::*;
use ssbh_data::{adj_data::AdjEntryData, matl_data::MatlEntryData};
use ssbh_wgpu::{RenderModel, next_frame};
use std::sync::LazyLock;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

mod alts_list;
mod anim_list;
mod animation_bar;
mod file_list;
pub mod icon;
mod menu;
mod rendering;
mod shortcut;
mod swing_list;
mod window;

pub static LOGGER: LazyLock<AppLogger> = LazyLock::new(|| AppLogger {
    messages: Mutex::new(Vec::new()),
});

// Create messages for updates instead of updating directly.
// This avoids mixing rendering and UI logic in the same function.
#[derive(Debug, PartialEq, Clone)]
pub enum RenderAction {
    UpdateRenderSettings,
    UpdateCamera,
    Model(RenderModelAction),
    UpdateLighting,
    // TODO: Store the color here?
    UpdateClearColor,
    // TODO: thumbnails
}

#[derive(Debug, PartialEq, Clone)]
pub enum RenderModelAction {
    Update(usize),
    Remove(usize),
    UpdateMaterials {
        model_index: usize,
        modl: Option<ModlData>,
        matl: Option<MatlData>,
    },
    Refresh,
    Clear,
    HideAll,
    ShowAll,
    HideExpressions,
    HideInkMeshes,
    SelectMesh {
        model_index: usize,
        mesh_object_name: String,
        mesh_object_subindex: u64,
    },
}

#[derive(Debug, Clone)]
pub struct ScreenshotSettings {
    pub use_custom_resolution: bool,
    pub custom_width: u32,
    pub custom_height: u32,
}

impl Default for ScreenshotSettings {
    fn default() -> Self {
        Self {
            use_custom_resolution: false,
            custom_width: 1920,
            custom_height: 1080,
        }
    }
}

pub struct SsbhApp {
    pub render_actions: VecDeque<RenderAction>,

    pub should_update_thumbnails: bool,
    pub should_validate_models: bool,

    pub release_info: LatestReleaseInfo,

    pub screenshot_to_render: Option<PathBuf>,
    pub animation_gif_to_render: Option<PathBuf>,
    pub animation_image_sequence_to_render: Option<PathBuf>,
    pub clipboard_screenshot_pending: bool,
    pub clipboard_gif_pending: bool,
    pub gif_recording: Option<GifRecordingState>,
    pub capture_notification: Option<CaptureNotification>,
    pub temp_capture_storage: TempCaptureStorage,
    pub screenshot_settings: ScreenshotSettings,
    pub region_screenshot: RegionScreenshotState,
    pub update_download: UpdateDownload,

    pub material_presets: Vec<MatlEntryData>,
    pub default_presets: Vec<MatlEntryData>,

    pub red_checkerboard: egui::TextureId,
    pub yellow_checkerboard: egui::TextureId,

    pub draw_bone_names: bool,
    pub draw_lighting_names: bool,
    pub enable_helper_bones: bool,

    pub ui_state: UiState,
    // TODO: Is parallel list with models the best choice here?
    pub models: Vec<ModelFolderState>,
    // pub render_models: Vec<RenderModel>,
    pub default_thumbnails: Vec<Thumbnail>,
    pub animation_state: AnimationState,
    pub swing_state: SwingState,
    pub thrown_link_state: ThrownLinkState,

    pub show_left_panel: bool,
    pub show_right_panel: bool,
    pub show_bottom_panel: bool,

    pub camera_state: CameraState,

    pub preferences: AppPreferences,

    pub markdown_cache: CommonMarkCache,

    pub previous_viewport_width: f32,
    pub previous_viewport_height: f32,

    pub has_initialized_zoom_factor: bool,

    /// Temporary model texture override while editing nutexb channel lightness.
    pub nutexb_model_preview: Option<NutexbModelPreview>,
}

pub fn plasma_colormap(ui: &mut Ui) -> Response {
    ui.add(
        egui::Image::new(egui::include_image!("icons/plasma8.svg"))
            .maintain_aspect_ratio(false)
            .fit_to_exact_size(egui::vec2(256.0, 24.0)),
    )
}

#[derive(Default)]
pub struct UiState {
    // TODO: Allow more than one open editor of each type?
    pub material_editor_open: bool,
    pub render_settings_open: bool,
    pub camera_settings_open: bool,
    pub stage_lighting_open: bool,
    pub preset_editor_open: bool,
    pub right_panel_tab: PanelTab,
    pub log_window_open: bool,
    pub preferences_window_open: bool,
    pub device_info_window_open: bool,
    pub screenshot_settings_open: bool,
    pub update_status_message: Option<String>,

    // TODO: Is there a better way to track this?
    // Clicking an item in the file list sets the selected index.
    // If the index is not None, the corresponding editor stays open.
    pub selected_folder_index: Option<usize>,
    // Selected index in the selected folder for files of a given type.
    pub open_skel: Option<usize>,
    pub open_hlpb: Option<usize>,
    pub open_matl: Option<usize>,
    pub open_modl: Option<usize>,
    pub open_mesh: Option<usize>,
    pub open_nutexb: Option<usize>,
    pub open_adj: Option<usize>,
    pub open_anim: Option<usize>,
    pub open_meshex: Option<usize>,

    pub matl_editor: MatlEditorState,
    pub preset_editor: MatlEditorState,
    pub anim_editor: AnimEditorState,
    pub skel_editor: SkelEditorState,
    pub modl_editor: ModlEditorState,
    pub stage_lighting: StageLightingState,
    pub nutexb: NutexbViewerState,
    pub hlpb_editor: HlpbEditorState,
    pub mesh_editor: MeshEditorState,
    pub nutexb_editor: NutexbEditorState,
    pub move_tool: MoveToolState,
}

pub struct NutexbViewerState {
    pub rect: egui::Rect,
    /// Tracks the previously opened `(folder_index, nutexb_index)` so preview
    /// edits can be reset when switching files.
    pub last_open: Option<(usize, usize)>,
    /// Lightness offset applied to all channels before per-channel adjustments.
    pub general_lightness: i32,
}

impl Default for NutexbViewerState {
    fn default() -> Self {
        Self {
            rect: egui::Rect {
                min: egui::Pos2 { x: 0.0, y: 0.0 },
                max: egui::Pos2 { x: 512.0, y: 512.0 },
            },
            last_open: None,
            general_lightness: 0,
        }
    }
}

/// Live GPU preview of channel lightness on the 3D model.
///
/// While active, the model samples an RGBA blit of the original texture with
/// lightness applied. The Nutexb Viewer still samples `original` so shader
/// lightness is not applied twice.
pub struct NutexbModelPreview {
    pub folder_index: usize,
    pub file_name: String,
    pub original: (wgpu::Texture, wgpu::TextureViewDimension),
    pub preview: wgpu::Texture,
    pub last_lightness: [i32; 4],
}

#[derive(Default)]
pub struct NutexbEditorState {
    /// The `(folder_index, file_index)` of the nutexb currently being renamed.
    pub renaming: Option<(usize, usize)>,
    pub rename_text: String,
    pub commit_rename: bool,
}

#[derive(Default)]
pub struct SkelEditorState {
    pub mode: SkelMode,
}

#[derive(PartialEq, Eq, Default)]
pub enum SkelMode {
    #[default]
    List,
    Hierarchy,
}

#[derive(PartialEq, Eq, Default)]
pub enum PresetMode {
    User,
    #[default]
    Default,
}

#[derive(Default)]
pub struct MatlEditorState {
    pub selected_material_index: usize,
    pub hovered_material_index: Option<usize>,
    pub texture_to_edit_index: Option<usize>,

    pub matl_preset_window_open: bool,
    pub preset_mode: PresetMode,
    pub selected_preset_index: usize,

    pub shader_finder_window_open: bool,
    pub shader_finder: ShaderFinderState,
}

pub struct ShaderFinderState {
    pub selected_shader: String,

    // TODO: Store just the used params instead?
    pub has_float: [bool; 20],
    pub has_boolean: [bool; 20],
    pub has_texture: [bool; 20],
    pub has_vector: [bool; 48],

    pub discard: bool,
    pub premultiplied: bool,
    pub receives_shadow: bool,
    pub sh: bool,
    pub lighting: bool,
    pub anisotropic_rotation: bool,

    pub color_set1: bool,
    pub color_set2: bool,
    pub color_set2_1: bool,
    pub color_set2_2: bool,
    pub color_set2_3: bool,
    pub color_set3: bool,
    pub color_set4: bool,
    pub color_set5: bool,
    pub color_set6: bool,
    pub color_set7: bool,
    pub map1: bool,
    pub bake1: bool,
    pub uv_set: bool,
    pub uv_set1: bool,
    pub uv_set2: bool,
}

impl Default for ShaderFinderState {
    fn default() -> Self {
        Self {
            selected_shader: Default::default(),
            has_float: Default::default(),
            has_boolean: Default::default(),
            has_texture: Default::default(),
            has_vector: [false; 48],
            discard: false,
            premultiplied: false,
            receives_shadow: false,
            sh: false,
            lighting: false,
            anisotropic_rotation: false,
            color_set1: false,
            color_set2: false,
            color_set2_1: false,
            color_set2_2: false,
            color_set2_3: false,
            color_set3: false,
            color_set4: false,
            color_set5: false,
            color_set6: false,
            color_set7: false,
            map1: false,
            bake1: false,
            uv_set: false,
            uv_set1: false,
            uv_set2: false,
        }
    }
}

#[derive(Default)]
pub struct ModlEditorState {
    pub editor_tab: ModlEditorTab,
}

#[derive(PartialEq, Eq, Default)]
pub enum ModlEditorTab {
    #[default]
    Assignments,
    Files,
}

#[derive(Default)]
pub struct HlpbEditorState {
    pub editor_tab: HlpbEditorTab,
    pub aim_constraint_index: usize,
    pub orient_constraint_index: usize,
}

#[derive(PartialEq, Eq, Default)]
pub enum HlpbEditorTab {
    #[default]
    Orient,
    Aim,
}

#[derive(Default)]
pub struct MeshEditorState {
    pub selected_index: usize,
}

#[derive(Default)]
pub struct StageLightingState {
    pub light: Option<PathBuf>,
    pub reflection_cube_map: Option<PathBuf>,
    pub color_grading_lut: Option<PathBuf>,
    pub chara_shpc: Option<PathBuf>,
    pub stage_shpc: Option<PathBuf>,
}

#[derive(PartialEq, Eq, Default)]
pub enum AnimEditorTab {
    #[default]
    Hierarchy,
    Graph,
    List,
}

#[derive(Default)]
pub struct AnimEditorState {
    pub editor_tab: AnimEditorTab,
    pub selected_group_index: Option<usize>,
    pub selected_node_index: Option<usize>,
    pub selected_track_index: Option<usize>,
}

const ICON_SIZE: f32 = 18.0;
const ICON_TEXT_SIZE: f32 = 14.0;
pub const ERROR_COLOR: egui::Color32 = egui::Color32::from_rgb(240, 80, 80);
pub const WARNING_COLOR: egui::Color32 = egui::Color32::from_rgb(255, 210, 0);

// Keep track of what UI should be displayed.
#[derive(PartialEq, Eq, Default)]
pub enum PanelTab {
    #[default]
    Mesh,
    Anim,
    Swing,
    Alts,
}

impl SsbhApp {
    pub fn add_folder_to_workspace_from_dialog(&mut self, clear_workspace: bool) {
        if let Some(folder) = FileDialog::new().pick_folder() {
            self.add_folder_to_workspace(folder, clear_workspace);
        }
    }

    pub fn add_folder_to_workspace<P: AsRef<Path>>(&mut self, folder: P, clear_workspace: bool) {
        // Don't clear existing files if the user cancels the dialog.
        if clear_workspace {
            self.clear_workspace();
        }

        // Load recursively for nested folders like stages.
        let mut new_models = ssbh_wgpu::load_model_folders(&folder);
        for (path, model) in &mut new_models {
            if let Err(e) = crate::pokken::try_load_pokken(path, model) {
                log::error!("Failed to load Pokken files in {}: {e}", path.display());
            }
        }

        // Don't add any folders that have already been added.
        new_models.retain(|(p, _)| !self.models.iter().any(|m| &m.folder_path == p));

        // List folders alphabetically.
        new_models.sort_by_key(|(p, _)| p.clone());

        self.animation_state
            .animations
            .extend(new_models.iter().enumerate().map(|(i, (_, model))| {
                if let Some(anim_index) = model.anims.iter().position(|(f, _)| f == "model.nuanmb")
                {
                    // The model.nuanmb always plays, so assign it automatically.
                    vec![AnimationSlot {
                        is_enabled: true,
                        visibility_only: false,
                        animation: Some(AnimationIndex {
                            folder_index: self.models.len() + i,
                            anim_index,
                        }),
                    }]
                } else {
                    // Add a dummy animation to prompt the user to select one.
                    vec![AnimationSlot::new()]
                }
            }));

        self.swing_state
            .selected_swing_folders
            .extend(std::iter::repeat_n(None, new_models.len()));

        // Use an empty set since we can't predict the collisions hashes.
        // This has the side effect of hiding all collisions by default.
        self.swing_state
            .hidden_collisions
            .extend(std::iter::repeat_n(HashSet::new(), new_models.len()));

        self.thrown_link_state
            .attacker_model
            .extend(std::iter::repeat_n(None, new_models.len()));

        for (path, model) in new_models {
            let model_state = load_model(path, model);
            self.models.push(model_state);
        }

        self.sort_files();

        // TODO: Only validate the models that were added?
        self.should_validate_models = true;
        self.should_update_thumbnails = true;
        // Rebuilds render models, so reapply poses or both characters go back to bind pose.
        self.animation_state.should_update_animations = true;
        // TODO: Only load new render models for better performance.
        self.render_actions
            .push_back(RenderAction::Model(RenderModelAction::Refresh));

        self.add_recent_folder(folder);
    }

    fn add_recent_folder<P: AsRef<Path>>(&mut self, folder: P) {
        let new_folder = folder.as_ref().to_string_lossy().to_string();

        if let Some(i) = self
            .preferences
            .recent_folders
            .iter()
            .position(|f| f == &new_folder)
        {
            // Move a folder back to the front if it was seen before.
            self.preferences.recent_folders.remove(i);
        }

        self.preferences.recent_folders.insert(0, new_folder);

        // Only keep track of a limited number of recent folders.
        self.preferences.recent_folders.truncate(10);
    }

    pub fn reload_workspace(&mut self, keep_viewport_transform: bool) {
        // This also reloads animations since animations are stored as indices.
        for model in &mut self.models {
            model.reload();
            if !keep_viewport_transform {
                model.reset_viewport_transform();
            }
        }
        self.sort_files();

        self.render_actions
            .push_back(RenderAction::Model(RenderModelAction::Refresh));
        self.should_update_thumbnails = true;
        self.should_validate_models = true;
        // Reloaded models should have their animations applied.
        // This includes if the animation playback is paused.
        self.animation_state.should_update_animations = true;
        // Re-read an imported camera animation so reload picks up file changes
        // and reapplies it after render models are rebuilt.
        self.render_actions.push_back(RenderAction::UpdateCamera);
    }

    pub fn clear_workspace(&mut self) {
        // TODO: Is it easier to have dedicated reset methods?
        self.models = Vec::new();
        self.render_actions
            .push_back(RenderAction::Model(RenderModelAction::Clear));
        self.animation_state.animations = Vec::new();
        self.swing_state.selected_swing_folders = Vec::new();
        self.swing_state.hidden_collisions = Vec::new();
        self.thrown_link_state = ThrownLinkState::default();
        self.camera_state.anim_path = None;
        self.render_actions.push_back(RenderAction::UpdateCamera);
        self.ui_state.move_tool.exit_edit();
        // TODO: Reset selected indices?
        // TODO: Is there an easy way to write this?
    }

    fn sort_files(&mut self) {
        // Don't sort the model folders themselves so render models and animations stay in sync.
        for model in &mut self.models {
            // Sort by file name for consistent ordering in the UI.
            model.model.adjs.sort_by(|(n1, _), (n2, _)| n1.cmp(n2));
            model.model.anims.sort_by(|(n1, _), (n2, _)| n1.cmp(n2));
            model.model.matls.sort_by(|(n1, _), (n2, _)| n1.cmp(n2));
            model.model.meshes.sort_by(|(n1, _), (n2, _)| n1.cmp(n2));
            model.model.modls.sort_by(|(n1, _), (n2, _)| n1.cmp(n2));
            model.model.nutexbs.sort_by(|(n1, _), (n2, _)| n1.cmp(n2));
            model.model.skels.sort_by(|(n1, _), (n2, _)| n1.cmp(n2));
        }
    }

    fn update_model_thumbnails(&mut self, wgpu_state: &egui_wgpu::RenderState) {
        if self.should_update_thumbnails {
            for (i, model) in self.models.iter_mut().enumerate() {
                let binding = &mut wgpu_state.renderer.write();
                let render_state: &RenderState = binding.callback_resources.get().unwrap();

                // Split into two steps to avoid mutably and immutably borrowing egui renderer.
                let thumbnails = generate_model_thumbnails(
                    binding,
                    &model.model,
                    &render_state.render_models[i],
                    &wgpu_state.device,
                    &wgpu_state.queue,
                );

                model.thumbnails = thumbnails
                    .into_iter()
                    .map(|(name, view, dimension)| {
                        let id = binding.register_native_texture(
                            &wgpu_state.device,
                            &view,
                            wgpu::FilterMode::Nearest,
                        );
                        (name, id, dimension)
                    })
                    .collect();
            }
            self.should_update_thumbnails = false;
        }
    }

    fn get_hovered_material_label(&self, folder_index: usize) -> Option<&str> {
        Some(
            self.models
                .get(folder_index)?
                .model
                .find_matl()?
                .entries
                .get(self.ui_state.matl_editor.hovered_material_index?)?
                .material_label
                .as_str(),
        )
    }

    fn central_panel(
        &mut self,
        ui: &mut Ui,
        render_state: &mut RenderState,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        wgpu_state: &egui_wgpu::RenderState,
    ) {
        let rect = ui.available_rect_before_wrap();
        self.region_screenshot.viewport_rect = rect;

        // Convert logical points to physical pixels.
        let scale_factor = ui.pixels_per_point();
        let width = rect.width() * scale_factor;
        let height = rect.height() * scale_factor;

        let (camera_pos, _, _, mvp_matrix) =
            calculate_mvp(width.max(1.0), height.max(1.0), &self.camera_state.values);
        let camera_pos = camera_pos.truncate();

        let camera_lock = handle_move_tool_input(
            ui,
            rect,
            mvp_matrix,
            camera_pos,
            &mut self.ui_state.move_tool,
            &mut self.models,
            &mut render_state.render_models,
            self.region_screenshot.active,
        );

        // It's possible to interact with the UI with the mouse over the viewport.
        // Disable tracking the mouse in this case to prevent unwanted camera rotations.
        // This mostly affects resizing the left and right side panels.
        let ui_contains_pointer = ui.ui_contains_pointer();
        self.camera_state.user_moved_camera = false;
        if camera_lock.allow_camera
            && !self.region_screenshot.active
            && !ui.egui_wants_keyboard_input()
            && !ui.egui_is_using_pointer()
        {
            let moved = ui.input(|input| {
                // Handle camera input here to get the viewport's actual size.
                handle_input(
                    &mut self.camera_state,
                    input,
                    height,
                    ui_contains_pointer,
                    camera_lock.allow_primary_drag,
                )
            });
            self.camera_state.user_moved_camera = moved;
        }

        if width > 0.0 && height > 0.0 {
            self.process_capture_requests(
                ui.ctx(),
                device,
                queue,
                render_state,
                wgpu_state.target_format,
            );

            self.refresh_render_state(device, queue, render_state, width, height, 1.0);

            // Cache previous dimensions since we don't have a resize event handler.
            if width != self.previous_viewport_width || height != self.previous_viewport_height {
                // TODO: Why are there fractional pixel dimensions even with a scale factor of 1.0?
                render_state.renderer.resize(
                    device,
                    width.round() as u32,
                    height.round() as u32,
                    1.0,
                );

                self.previous_viewport_width = width;
                self.previous_viewport_height = height;
            }
        }

        // Recalculate after camera input so gizmos line up with the new view.
        let (camera_pos, _, _, mvp_matrix) =
            calculate_mvp(width.max(1.0), height.max(1.0), &self.camera_state.values);
        let camera_pos = camera_pos.truncate();
        // TODO: Find a way to avoid clone?
        let cb = egui_wgpu::Callback::new_paint_callback(
            rect,
            ViewportCallback {
                width,
                height,
                scale_factor,
                draw_bone_names: self.draw_bone_names,
                draw_lighting_names: self.draw_lighting_names,
                mvp_matrix,
                hidden_collisions: self.swing_state.hidden_collisions.clone(),
            },
        );
        ui.painter().add(cb);

        draw_move_tool_overlay(
            ui,
            rect,
            mvp_matrix,
            camera_pos,
            &mut self.ui_state.move_tool,
            &self.models,
            self.region_screenshot.active,
        );

        if let Some(file) = self.animation_gif_to_render.take() {
            match render_animation_to_gif(
                self,
                render_state,
                file,
                width as u32,
                height as u32,
                wgpu_state.target_format,
                false,
            ) {
                Ok(recording) => {
                    self.gif_recording = Some(recording);
                    ui.ctx().request_repaint();
                }
                Err(e) => error!("{e}"),
            }
        }

        if let Some(file) = self.animation_image_sequence_to_render.clone() {
            render_animation_to_image_sequence(
                self,
                device,
                queue,
                render_state,
                width as u32,
                height as u32,
                file,
                wgpu_state.target_format,
            );
            self.animation_image_sequence_to_render = None;
            render_state.update_clear_color(self.preferences.viewport_color);
        }

        if let Some(file) = &self.screenshot_to_render {
            let (shot_width, shot_height) = if self.screenshot_settings.use_custom_resolution {
                (
                    self.screenshot_settings.custom_width,
                    self.screenshot_settings.custom_height,
                )
            } else {
                (width as u32, height as u32)
            };
            let image = render_screenshot(
                device,
                queue,
                render_state,
                shot_width,
                shot_height,
                wgpu_state.target_format,
            );
            if let Err(e) = image.save(file) {
                error!("Error saving screenshot to {file:?}: {e}");
            }
            self.screenshot_to_render = None;
            render_state.update_clear_color(self.preferences.viewport_color);
        }
    }

    fn show_windows(&mut self, ctx: &Context, render_state: &mut RenderState) {
        render_settings_window(
            ctx,
            &mut render_state.render_settings,
            &mut render_state.model_render_options,
            &mut render_state.skinning_settings,
            &mut self.ui_state.render_settings_open,
            &mut self.draw_bone_names,
            &mut self.draw_lighting_names,
            &mut self.enable_helper_bones,
        );
        if self.ui_state.render_settings_open {
            self.render_actions
                .push_back(RenderAction::UpdateRenderSettings);
        }

        if camera_settings_window(
            ctx,
            &mut self.ui_state.camera_settings_open,
            &mut self.camera_state,
            &mut self.preferences.default_camera,
        ) {
            self.render_actions.push_back(RenderAction::UpdateCamera);
        }

        device_info_window(
            ctx,
            &mut self.ui_state.device_info_window_open,
            &render_state.adapter_info,
        );

        if stage_lighting_window(
            ctx,
            &mut self.ui_state.stage_lighting_open,
            &mut self.ui_state.stage_lighting,
        ) {
            self.render_actions.push_back(RenderAction::UpdateLighting);
        }

        log_window(ctx, &mut self.ui_state.log_window_open);

        if preferences_window(
            ctx,
            &mut self.preferences,
            &mut self.ui_state.preferences_window_open,
        ) {
            update_color_theme(&self.preferences, ctx);
            self.render_actions
                .push_back(RenderAction::UpdateClearColor);
            ctx.set_zoom_factor(self.preferences.scale_factor);
        } else {
            self.preferences.scale_factor = ctx.zoom_factor();
        }

        // Only edit the user presets.
        preset_editor(
            ctx,
            &mut self.ui_state,
            &mut self.material_presets,
            &self.default_thumbnails,
            render_state.shared_data.database(),
            self.red_checkerboard,
            self.yellow_checkerboard,
            self.preferences.dark_mode,
        );

        // Don't reopen the window once closed.
        if self.release_info.should_show_update {
            if self.preferences.auto_download_updates
                && let Some(release) = &self.release_info.new_release
            {
                self.update_download.start_from_release(release);
            }
            if new_release_window(
                ctx,
                &mut self.release_info,
                &mut self.markdown_cache,
                &self.update_download,
            ) {
                let info = crate::update::check_for_updates_now();
                if info.should_show_update {
                    if self.preferences.auto_download_updates
                        && let Some(release) = &info.new_release
                    {
                        self.update_download.start_from_release(release);
                    }
                    self.release_info = info;
                }
            }
        }
        update_status_window(ctx, &mut self.ui_state.update_status_message);

        screenshot_settings_window(
            ctx,
            &mut self.ui_state.screenshot_settings_open,
            &mut self.screenshot_settings,
        );

        if let Some(recording) = &self.gif_recording {
            let (completed, total) = recording.progress();
            gif_recording_window(ctx, completed, total);
        }

        if let Some(notification) = &self.capture_notification {
            if notification.expired(ctx) {
                self.capture_notification = None;
            } else {
                capture_notification_toast(ctx, &notification.message);
            }
        }
    }

    fn process_capture_requests(
        &mut self,
        ctx: &Context,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        render_state: &mut RenderState,
        surface_format: wgpu::TextureFormat,
    ) {
        if self.clipboard_screenshot_pending {
            self.clipboard_screenshot_pending = false;
            let file = self.temp_capture_storage.next_path("png");
            match save_screenshot_to_clipboard(
                self,
                device,
                queue,
                render_state,
                CLIPBOARD_CAPTURE_WIDTH,
                CLIPBOARD_CAPTURE_HEIGHT,
                surface_format,
                file,
            ) {
                Ok(()) => {
                    self.capture_notification = Some(CaptureNotification::new(
                        ctx,
                        "Screenshot copied to clipboard",
                    ));
                }
                Err(e) => {
                    error!("{e}");
                    self.capture_notification = Some(CaptureNotification::new(ctx, e));
                }
            }
            self.animation_state.should_update_animations = true;
        }

        if let Some(pending) = self.region_screenshot.pending.take() {
            match save_region_screenshot_to_clipboard(
                self,
                device,
                queue,
                render_state,
                pending.selection,
                pending.viewport,
                surface_format,
            ) {
                Ok(()) => {
                    self.capture_notification = Some(CaptureNotification::new(
                        ctx,
                        "Region screenshot copied to clipboard",
                    ));
                }
                Err(e) => {
                    error!("{e}");
                    self.capture_notification = Some(CaptureNotification::new(ctx, e));
                }
            }
            self.animation_state.should_update_animations = true;
        }

        if self.clipboard_gif_pending && self.gif_recording.is_none() {
            self.clipboard_gif_pending = false;
            let file = self.temp_capture_storage.next_path("gif");
            match render_animation_to_gif(
                self,
                render_state,
                file,
                GIF_CAPTURE_WIDTH,
                GIF_CAPTURE_HEIGHT,
                surface_format,
                true,
            ) {
                Ok(recording) => {
                    self.gif_recording = Some(recording);
                    ctx.request_repaint();
                }
                Err(e) => {
                    error!("{e}");
                    self.capture_notification = Some(CaptureNotification::new(ctx, e));
                }
            }
        }

        if self.gif_recording.is_some() {
            let mut recording = self.gif_recording.take().unwrap();
            match recording.tick(self, device, queue, render_state) {
                Ok(GifRecordingTick::InProgress) => {
                    self.gif_recording = Some(recording);
                    ctx.request_repaint();
                }
                Ok(GifRecordingTick::Complete) => {
                    let copy_to_clipboard = recording.copies_to_clipboard();
                    match recording.finish(self, render_state) {
                        Ok(()) => {
                            if copy_to_clipboard {
                                self.capture_notification =
                                    Some(CaptureNotification::new(ctx, "GIF copied to clipboard"));
                            }
                        }
                        Err(e) => {
                            error!("{e}");
                            self.capture_notification = Some(CaptureNotification::new(ctx, e));
                        }
                    }
                }
                Err(e) => {
                    error!("{e}");
                    recording.cancel(self, render_state);
                    self.capture_notification = Some(CaptureNotification::new(ctx, e));
                }
            }
        }
    }

    fn file_editors(&mut self, ctx: &Context, render_state: &mut RenderState) -> bool {
        let mut file_changed = false;

        let overlay = self
            .ui_state
            .selected_folder_index
            .map(|folder_index| {
                crate::material_anim::collect_overlay(
                    self.animation_state
                        .animations
                        .get(folder_index)
                        .map(|slots| slots.as_slice())
                        .unwrap_or(&[]),
                    &self.models,
                    self.animation_state.current_frame,
                    self.animation_state.should_loop,
                )
            })
            .unwrap_or_default();
        let keyframe_target = self
            .ui_state
            .selected_folder_index
            .and_then(|folder_index| {
                crate::material_anim::last_enabled_anim(
                    self.animation_state
                        .animations
                        .get(folder_index)
                        .map(|slots| slots.as_slice())
                        .unwrap_or(&[]),
                    &self.models,
                )
            });
        let mut pending_anim_edits = Vec::new();
        let mut save_material_anims = false;

        // TODO: use open_editor for matl as well?
        // The functions would take an additional ui parameter.
        if let Some(folder_index) = self.ui_state.selected_folder_index
            && let Some(model) = self.models.get_mut(folder_index)
        {
            // TODO: Group added state and implement the Editor trait.
            if let Some(matl_index) = self.ui_state.open_matl {
                let save_folder = model
                    .model
                    .matls
                    .get(matl_index)
                    .map(|(name, _)| model.save_folder_for(name).to_path_buf());
                if let Some((name, Some(matl))) = model.model.matls.get_mut(matl_index)
                    && let Some(save_folder) = save_folder.as_ref()
                {
                    let output = matl_editor(
                        ctx,
                        save_folder,
                        name,
                        &mut self.ui_state.matl_editor,
                        matl,
                        find_file_mut(&mut model.model.modls, "model.numdlb"),
                        model
                            .validation
                            .matl_errors
                            .get(&matl_index)
                            .map(|e| e.as_slice())
                            .unwrap_or_default(),
                        &model.thumbnails,
                        &self.default_thumbnails,
                        render_state.shared_data.database(),
                        &mut self.material_presets,
                        &self.default_presets,
                        self.red_checkerboard,
                        self.yellow_checkerboard,
                        self.preferences.dark_mode,
                        &overlay,
                        keyframe_target.as_ref(),
                    );
                    pending_anim_edits = output.anim_edits;
                    save_material_anims = output.save_anims;
                    let response = output.response;
                    // TODO: This modifies the model.numdlb when renaming materials.
                    response.set_changed(&mut model.changed.matls[matl_index]);
                    file_changed |= response.changed;

                    if !response.open {
                        // Close the window.
                        self.ui_state.open_matl = None;
                    }

                    // Update on change to avoid costly state changes every frame.
                    if response.changed {
                        // Reassign materials in case material or shader labels changed.
                        // This is necessary for error checkerboards to display properly.
                        // Perform a cheap clone to avoid lifetime issues.
                        self.render_actions.push_back(RenderAction::Model(
                            RenderModelAction::UpdateMaterials {
                                model_index: folder_index,
                                modl: model.model.find_modl().cloned(),
                                matl: model.model.find_matl().cloned(),
                            },
                        ));
                    }
                }
            }

            if open_editor::<MeshData>(
                ctx,
                model,
                &mut self.ui_state.open_mesh,
                &mut self.ui_state.mesh_editor,
                &mut self.render_actions,
                folder_index,
                self.preferences.dark_mode,
            ) {
                // The mesh editor has no high frequency edits (sliders), so reload on any change.
                self.render_actions
                    .push_back(RenderAction::Model(RenderModelAction::Update(folder_index)));
                file_changed = true;
            }

            file_changed |= open_editor::<SkelData>(
                ctx,
                model,
                &mut self.ui_state.open_skel,
                &mut self.ui_state.skel_editor,
                &mut self.render_actions,
                folder_index,
                self.preferences.dark_mode,
            );

            if open_editor::<ModlData>(
                ctx,
                model,
                &mut self.ui_state.open_modl,
                &mut self.ui_state.modl_editor,
                &mut self.render_actions,
                folder_index,
                self.preferences.dark_mode,
            ) {
                // Perform a cheap clone to avoid lifetime issues.
                self.render_actions.push_back(RenderAction::Model(
                    RenderModelAction::UpdateMaterials {
                        model_index: folder_index,
                        modl: model.model.find_modl().cloned(),
                        matl: model.model.find_matl().cloned(),
                    },
                ));
                file_changed = true;
            }

            if open_editor::<HlpbData>(
                ctx,
                model,
                &mut self.ui_state.open_hlpb,
                &mut self.ui_state.hlpb_editor,
                &mut self.render_actions,
                folder_index,
                self.preferences.dark_mode,
            ) {
                // Reapply the animation constraints in the viewport.
                self.animation_state.should_update_animations = true;
                file_changed = true;
            }

            file_changed |= open_editor::<AdjData>(
                ctx,
                model,
                &mut self.ui_state.open_adj,
                &mut (),
                &mut self.render_actions,
                folder_index,
                self.preferences.dark_mode,
            );

            if open_editor::<AnimData>(
                ctx,
                model,
                &mut self.ui_state.open_anim,
                &mut self.ui_state.anim_editor,
                &mut self.render_actions,
                folder_index,
                self.preferences.dark_mode,
            ) {
                // Reapply the animations in the viewport.
                self.animation_state.should_update_animations = true;
                file_changed = true;
            }

            if open_editor::<MeshExData>(
                ctx,
                model,
                &mut self.ui_state.open_meshex,
                &mut (),
                &mut self.render_actions,
                folder_index,
                self.preferences.dark_mode,
            ) {
                // MeshEx settings require reloading the render model.
                self.render_actions
                    .push_back(RenderAction::Model(RenderModelAction::Update(folder_index)));
                file_changed = true;
            }

            if let Some(nutexb_index) = self.ui_state.open_nutexb {
                let file_name = model
                    .model
                    .nutexbs
                    .get(nutexb_index)
                    .map(|(name, _)| name.clone());
                let folder_path = file_name
                    .as_ref()
                    .map(|name| model.save_folder_for(name).to_path_buf())
                    .unwrap_or_else(|| model.folder_path.clone());

                let open_key = (folder_index, nutexb_index);
                if self.ui_state.nutexb.last_open != Some(open_key) {
                    // Reset preview-only edits when switching textures.
                    render_state.texture_render_settings.channel_lightness = [0; 4];
                    self.ui_state.nutexb.general_lightness = 0;
                    render_state.texture_render_settings.mipmap = 0.0;
                    render_state.texture_render_settings.layer = 0;
                    self.ui_state.nutexb.last_open = Some(open_key);
                }

                let response = file_name.as_ref().and_then(|file_name| {
                    let (_, nutexb) = model.model.nutexbs.get_mut(nutexb_index)?;
                    let nutexb = nutexb.as_mut()?;
                    Some(nutexb_viewer(
                        ctx,
                        &folder_editor_title(&folder_path, file_name),
                        &mut self.ui_state.nutexb,
                        nutexb,
                        &mut render_state.texture_render_settings,
                        &folder_path,
                        file_name,
                    ))
                });

                if let Some(response) = response {
                    if response.changed {
                        // Full model reload recreates textures; drop the live preview.
                        self.nutexb_model_preview = None;
                        self.render_actions.push_back(RenderAction::Model(
                            RenderModelAction::Update(folder_index),
                        ));
                        self.should_update_thumbnails = true;
                        file_changed = true;
                    }

                    if let Some(changed) = model.changed.nutexbs.get_mut(nutexb_index) {
                        response.set_changed(changed);
                    }

                    if !response.open {
                        self.ui_state.open_nutexb = None;
                        self.ui_state.nutexb.last_open = None;
                    }
                }
            }
        }

        if !pending_anim_edits.is_empty() {
            let frame = self.animation_state.current_frame;
            let should_loop = self.animation_state.should_loop;
            for edit in &pending_anim_edits {
                if crate::material_anim::apply_edit(&mut self.models, edit, frame, should_loop) {
                    crate::material_anim::mark_anim_changed(&mut self.models, edit.anim_index);
                }
            }
            self.animation_state.should_update_animations = true;
        }

        if save_material_anims {
            let mut anims = overlay.unique_anims();
            if let Some(target) = &keyframe_target
                && !anims.contains(&target.anim_index)
            {
                anims.push(target.anim_index);
            }
            for anim_index in anims {
                if crate::material_anim::save_animation(&self.models, anim_index) {
                    crate::material_anim::clear_anim_changed(&mut self.models, anim_index);
                }
            }
        }

        file_changed
    }

    pub fn max_final_frame_index(&self, render_state: &RenderState) -> f32 {
        // Find the minimum number of frames to cover all animations.
        // This should include stage animations like lighting and cameras.
        self.animation_state
            .animations
            .iter()
            .flat_map(|model_animations| {
                model_animations
                    .iter()
                    .filter_map(|a| a.animation.as_ref())
                    .filter_map(|anim_index| {
                        let (_, anim) = AnimationIndex::get_animation(anim_index, &self.models)?;
                        Some(anim.as_ref()?.final_frame_index)
                    })
            })
            .chain(
                render_state
                    .lighting_data
                    .light
                    .as_ref()
                    .map(|a| a.final_frame_index),
            )
            .chain(
                render_state
                    .camera_anim
                    .as_ref()
                    .map(|a| a.final_frame_index),
            )
            .fold(0.0, f32::max)
    }

    fn files_list(&mut self, ui: &mut Ui) {
        ui.heading("Files");
        ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let mut folder_to_remove = None;

                for (folder_index, model) in self
                    .models
                    .iter_mut()
                    .enumerate()
                    .filter(|(_, model)| !model.model.is_empty())
                {
                    // TODO: Use folder icons for open vs closed.
                    CollapsingHeader::new(folder_display_name(model))
                        .id_salt(format!("folder.{folder_index}"))
                        .default_open(true)
                        .show(ui, |ui| {
                            show_folder_files(
                                &mut self.ui_state,
                                model,
                                ui,
                                folder_index,
                                self.preferences.dark_mode,
                            );
                        })
                        .header_response
                        .on_hover_text(model.folder_path.to_string_lossy())
                        .context_menu(|ui| {
                            // Prevent adding a file that already exists.
                            let mesh = model.model.find_mesh();
                            let should_add_adjb =
                                mesh.is_some() && model.model.find_adj().is_none();

                            if ui
                                .add_enabled(should_add_adjb, Button::new("Add model.adjb"))
                                .clicked()
                            {
                                // Add a missing adjb file based on the mesh.
                                // TODO: Disable if the adjb file isn't required?
                                add_new_adjb(model);

                                // Validate to prevent adding missing entries again in the adj editor.
                                self.should_validate_models = true;
                            }

                            // Prevent adding a file that already exists.
                            let mesh = model.model.find_mesh();
                            let should_add_meshex =
                                mesh.is_some() && model.model.find_meshex().is_none();

                            if ui
                                .add_enabled(should_add_meshex, Button::new("Add model.numshexb"))
                                .clicked()
                                && let Some(mesh) = mesh
                            {
                                let new_meshex = MeshExData::from_mesh_objects(&mesh.objects);
                                model
                                    .model
                                    .meshexes
                                    .push(("model.numshexb".to_owned(), Some(new_meshex)));
                                // Mark the new file as modified to prompt the user to save it.
                                model.changed.meshexes.push(true);
                            }

                            ui.separator();

                            // Use "Remove" since this doesn't delete the folder on disk.
                            if ui.button("Remove").clicked() {
                                folder_to_remove = Some(folder_index);
                            }
                        });
                }

                if let Some(folder_to_remove) = folder_to_remove {
                    if self.models.get(folder_to_remove).is_some() {
                        self.ui_state.move_tool.on_model_removed(folder_to_remove);
                        self.thrown_link_state.on_model_removed(folder_to_remove);
                        self.models.remove(folder_to_remove);
                    }
                    self.render_actions
                        .push_back(RenderAction::Model(RenderModelAction::Remove(
                            folder_to_remove,
                        )));
                }

                if self.ui_state.nutexb_editor.commit_rename {
                    self.ui_state.nutexb_editor.commit_rename = false;
                    if let Some((folder_index, file_index)) = self.ui_state.nutexb_editor.renaming {
                        let new_name = self.ui_state.nutexb_editor.rename_text.trim().to_owned();
                        self.ui_state.nutexb_editor.rename_text.clear();
                        self.ui_state.nutexb_editor.renaming = None;
                        self.rename_nutexb(folder_index, file_index, new_name);
                    }
                }
            });
    }

    fn rename_nutexb(&mut self, folder_index: usize, file_index: usize, new_stem: String) {
        let Some(model) = self.models.get_mut(folder_index) else {
            return;
        };
        let Some((old_name, _)) = model.model.nutexbs.get(file_index) else {
            return;
        };
        let old_name = old_name.clone();
        let new_name = if new_stem.to_lowercase().ends_with(".nutexb") {
            new_stem
        } else {
            format!("{new_stem}.nutexb")
        };
        if new_name == old_name || new_name.is_empty() {
            return;
        }

        let save_folder = model.save_folder_for(&old_name).to_path_buf();
        let old_path = save_folder.join(&old_name);
        let new_path = save_folder.join(&new_name);
        if let Err(e) = std::fs::rename(&old_path, &new_path) {
            error!("Failed to rename {old_name:?} to {new_name:?}: {e}");
            return;
        }

        if let Some(folder) = model.alt_preview.overlaid_save_folders.remove(&old_name) {
            model
                .alt_preview
                .overlaid_save_folders
                .insert(new_name.clone(), folder);
        }

        if let Some((name, _)) = model.model.nutexbs.get_mut(file_index) {
            *name = new_name.clone();
        }
        for (thumb_name, _, _) in &mut model.thumbnails {
            if thumb_name == &old_name {
                *thumb_name = new_name.clone();
            }
        }

        let old_stem = old_name.strip_suffix(".nutexb").unwrap_or(&old_name);
        let new_stem = new_name.strip_suffix(".nutexb").unwrap_or(&new_name);
        for (_, matl) in &mut model.model.matls {
            if let Some(matl) = matl {
                for entry in &mut matl.entries {
                    for texture in &mut entry.textures {
                        if texture.data == old_stem {
                            texture.data = new_stem.to_owned();
                        }
                    }
                }
            }
        }

        self.should_validate_models = true;
        self.should_update_thumbnails = true;
        self.render_actions
            .push_back(RenderAction::Model(RenderModelAction::Update(folder_index)));
    }

    fn bottom_panel(&mut self, ui: &mut Ui, render_state: &mut RenderState) {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let final_frame_index = self.max_final_frame_index(render_state);
            if let Some(action) = display_animation_bar(
                ui,
                &mut self.animation_state,
                final_frame_index,
                self.gif_recording.is_some(),
                self.region_screenshot.active,
            ) {
                match action {
                    AnimationBarAction::ScreenshotToClipboard => {
                        self.clipboard_screenshot_pending = true;
                    }
                    AnimationBarAction::RegionScreenshot => {
                        if self.region_screenshot.active {
                            self.region_screenshot.cancel();
                        } else {
                            self.region_screenshot.begin();
                        }
                    }
                    AnimationBarAction::RecordGifToClipboard => {
                        self.clipboard_gif_pending = true;
                    }
                }
            }

            // The next layout needs to be min since it's nested inside a centered layout.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                self.show_most_recent_log_message(ui);
            });
        });
    }

    fn show_most_recent_log_message(&mut self, ui: &mut Ui) {
        // The layout is right to left, so add in reverse order.
        if let Some((level, message)) = LOGGER.messages.lock().unwrap().last() {
            if ui.add_sized([60.0, 30.0], Button::new("Logs")).clicked() {
                self.ui_state.log_window_open = true;
            }

            // Clicking the message also opens the log window.
            let abbreviated_message = message.get(..40).unwrap_or_default().to_string() + "...";
            if ui
                .add(egui::Label::new(abbreviated_message).sense(egui::Sense::click()))
                .clicked()
            {
                self.ui_state.log_window_open = true;
            }

            log_level_icon(ui, level);
        }
    }

    fn right_panel(&mut self, ui: &mut Ui, render_state: &mut RenderState) {
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut self.ui_state.right_panel_tab,
                PanelTab::Mesh,
                RichText::new("Meshes").heading(),
            );
            ui.selectable_value(
                &mut self.ui_state.right_panel_tab,
                PanelTab::Anim,
                RichText::new("Animations").heading(),
            );
            ui.selectable_value(
                &mut self.ui_state.right_panel_tab,
                PanelTab::Swing,
                RichText::new("Swing").heading(),
            );
            ui.selectable_value(
                &mut self.ui_state.right_panel_tab,
                PanelTab::Alts,
                RichText::new("Recolors").heading(),
            );
        });

        let remaining_height = ui.available_height();
        ScrollArea::vertical()
            .auto_shrink([false; 2])
            .min_scrolled_height(remaining_height)
            .max_height(remaining_height)
            .show(ui, |ui| match self.ui_state.right_panel_tab {
                PanelTab::Mesh => mesh_list(self, ui, render_state),
                PanelTab::Anim => anim_list(self, ui),
                PanelTab::Swing => swing_list(self, ui),
                PanelTab::Alts => alts_list::alts_list(self, ui),
            });
    }

    pub fn get_nutexb_to_render<'a>(
        &'a self,
        render_models: &'a [RenderModel],
    ) -> Option<(
        &'a wgpu::Texture,
        &'a wgpu::TextureViewDimension,
        (u32, u32, u32),
    )> {
        let folder_index = self.ui_state.selected_folder_index?;
        let model = self.models.get(folder_index)?;
        let render_model = render_models.get(folder_index)?;

        // Assume file names are unique, so use the name instead of the index.
        let (name, _) = model.model.nutexbs.get(self.ui_state.open_nutexb?)?;

        // Prefer the original texture while a lightness preview is installed on the model,
        // so the Nutexb Viewer shader can apply lightness without doubling it.
        if let Some(preview) = &self.nutexb_model_preview
            && preview.folder_index == folder_index
            && preview.file_name == *name
        {
            let (texture, dim) = &preview.original;
            return Some((
                texture,
                dim,
                (
                    texture.width(),
                    texture.height(),
                    if *dim == wgpu::TextureViewDimension::D3 {
                        texture.depth_or_array_layers()
                    } else {
                        1
                    },
                ),
            ));
        }

        render_model.get_texture(name).map(|(texture, dim)| {
            (
                texture,
                dim,
                (
                    texture.width(),
                    texture.height(),
                    if *dim == wgpu::TextureViewDimension::D3 {
                        texture.depth_or_array_layers()
                    } else {
                        1
                    },
                ),
            )
        })
    }

    /// Live-update the 3D model textures to match Nutexb Viewer channel lightness.
    fn update_nutexb_model_lightness_preview(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        render_state: &mut RenderState,
    ) {
        let Some(folder_index) = self.ui_state.selected_folder_index else {
            self.clear_nutexb_model_preview(device, render_state);
            return;
        };
        let Some(nutexb_index) = self.ui_state.open_nutexb else {
            self.clear_nutexb_model_preview(device, render_state);
            return;
        };

        let lightness = combine_lightness(
            self.ui_state.nutexb.general_lightness,
            render_state.texture_render_settings.channel_lightness,
        );

        let preview_info = {
            let Some(model) = self.models.get(folder_index) else {
                self.clear_nutexb_model_preview(device, render_state);
                return;
            };
            let Some((file_name, Some(nutexb))) = model.model.nutexbs.get(nutexb_index) else {
                self.clear_nutexb_model_preview(device, render_state);
                return;
            };
            let is_2d = nutexb.footer.depth <= 1 && nutexb.footer.layer_count <= 1;
            let matl_entries = model.model.find_matl().map(|m| m.entries.clone());
            (file_name.clone(), is_2d, matl_entries, nutexb.clone())
        };
        let (file_name, is_2d, matl_entries, nutexb) = preview_info;

        let preview_matches = self
            .nutexb_model_preview
            .as_ref()
            .is_some_and(|p| p.folder_index == folder_index && p.file_name == file_name);

        if !is_2d || lightness == [0; 4] {
            if preview_matches {
                self.clear_nutexb_model_preview(device, render_state);
            }
            return;
        }

        if !preview_matches {
            self.clear_nutexb_model_preview(device, render_state);
        }

        let needs_upload = self
            .nutexb_model_preview
            .as_ref()
            .map(|p| p.last_lightness != lightness)
            .unwrap_or(true);

        if !needs_upload {
            return;
        }

        // Same decode + lightness math as File > Save, uploaded as uncompressed RGBA
        // with matching sRGB-ness so the model matches the applied result.
        let (rgba, width, height, format) = match lightness_preview_rgba8(&nutexb, lightness) {
            Ok(v) => v,
            Err(e) => {
                log::error!("Failed to build nutexb lightness preview: {e}");
                return;
            }
        };

        let Some(render_model) = render_state.render_models.get_mut(folder_index) else {
            return;
        };

        let preview_texture = if let Some(preview) = &self.nutexb_model_preview {
            preview.preview.clone()
        } else {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Nutexb Lightness Model Preview"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                // Allow the model to sample with either sRGB or non-sRGB views.
                view_formats: &[format.add_srgb_suffix(), format.remove_srgb_suffix()],
            })
        };

        // COPY_BYTES_PER_ROW_ALIGNMENT is 256.
        let unpadded_bytes_per_row = 4 * width;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let padded = if padded_bytes_per_row == unpadded_bytes_per_row {
            rgba
        } else {
            let mut padded = vec![0u8; (padded_bytes_per_row * height) as usize];
            for y in 0..height as usize {
                let src = y * unpadded_bytes_per_row as usize;
                let dst = y * padded_bytes_per_row as usize;
                padded[dst..dst + unpadded_bytes_per_row as usize]
                    .copy_from_slice(&rgba[src..src + unpadded_bytes_per_row as usize]);
            }
            padded
        };

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &preview_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &padded,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        if self.nutexb_model_preview.is_none() {
            let previous = render_model.replace_texture(
                &file_name,
                preview_texture.clone(),
                wgpu::TextureViewDimension::D2,
            );
            if let Some(matl_entries) = matl_entries.as_ref() {
                render_model.recreate_materials(device, matl_entries, &render_state.shared_data);
            }

            if let Some(original) = previous {
                self.nutexb_model_preview = Some(NutexbModelPreview {
                    folder_index,
                    file_name,
                    original,
                    preview: preview_texture,
                    last_lightness: lightness,
                });
            }
        } else if let Some(preview) = &mut self.nutexb_model_preview {
            preview.last_lightness = lightness;
        }
    }

    fn clear_nutexb_model_preview(
        &mut self,
        device: &wgpu::Device,
        render_state: &mut RenderState,
    ) {
        let Some(preview) = self.nutexb_model_preview.take() else {
            return;
        };

        let matl_entries = self
            .models
            .get(preview.folder_index)
            .and_then(|m| m.model.find_matl())
            .map(|m| m.entries.clone());

        if let Some(render_model) = render_state.render_models.get_mut(preview.folder_index) {
            render_model.replace_texture(
                &preview.file_name,
                preview.original.0,
                preview.original.1,
            );
            if let Some(matl_entries) = matl_entries.as_ref() {
                render_model.recreate_materials(device, matl_entries, &render_state.shared_data);
            }
        }
    }
}

impl eframe::App for SsbhApp {
    // TODO: split into view and update functions to simplify render updates (elm/mvu).
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        crate::widgets::tick_screen_eyedropper(ui.ctx());
        let current_frame_start = std::time::Instant::now();
        let binding = frame.wgpu_render_state();
        let wgpu_state = binding.as_ref().unwrap();
        let device = &wgpu_state.device;
        let queue = &wgpu_state.queue;

        self.update_model_thumbnails(wgpu_state);

        // TODO: Create a function for updating rendering stuff?
        // Access all the rendering state from a single item in the type map.
        // This avoids deadlock from trying to lock for each resource type.
        let binding = &mut wgpu_state.renderer.write();
        let render_state: &mut RenderState = binding.callback_resources.get_mut().unwrap();

        // This can be set by the mesh list and mesh editor.
        // Clear every frame so both sources can set is_selected to true.
        render_state.clear_selected_meshes();

        // TODO: Rework these fields to use Option<T>.
        let mask_model_index = self.ui_state.selected_folder_index.unwrap_or(0);
        render_state.model_render_options.mask_model_index = mask_model_index;
        self.get_hovered_material_label(mask_model_index)
            .unwrap_or("")
            .clone_into(&mut render_state.model_render_options.mask_material_label);

        // TODO: Find a better way to clear this every frame.
        self.ui_state.matl_editor.hovered_material_index = None;

        if self.animation_state.is_playing {
            let final_frame_index = self.max_final_frame_index(render_state);

            self.animation_state.current_frame = next_playback_frame(
                self.animation_state.current_frame,
                current_frame_start.duration_since(self.animation_state.previous_frame_start),
                final_frame_index,
                self.animation_state.playback_speed,
                self.animation_state.should_loop,
                self.animation_state.whole_frames,
                &mut self.animation_state.whole_frame_remainder,
            );
            // eframe is reactive by default, so we need to repaint.
            ui.request_repaint();
        }
        // Always update the frame times even if no animation is playing.
        // This avoids skipping when resuming playback.
        self.animation_state.previous_frame_start = current_frame_start;

        self.update_nutexb_model_lightness_preview(device, queue, render_state);

        if let Some((texture, dimension, size)) =
            self.get_nutexb_to_render(&render_state.render_models)
        {
            render_state.texture_renderer.update(
                device,
                queue,
                texture,
                *dimension,
                size,
                &render_settings_with_lightness(
                    &render_state.texture_render_settings,
                    self.ui_state.nutexb.general_lightness,
                ),
            );
        }

        ui.input_mut(|input| {
            if !self.region_screenshot.active
                && input.consume_key(egui::Modifiers::NONE, egui::Key::Space)
            {
                // Play or pause animation playback globally.
                self.animation_state.is_playing = !self.animation_state.is_playing;
            }

            for file in &input.raw.dropped_files {
                if let Some(path) = file.path.as_ref() {
                    if path.is_file() {
                        // Load the parent folder for files.
                        if let Some(parent) = path.parent() {
                            self.add_folder_to_workspace(parent, false);
                        }
                    } else {
                        self.add_folder_to_workspace(path, false);
                    }
                }
            }
        });

        if !self.has_initialized_zoom_factor {
            // Set zoom factor here instead of creation to avoid crashes.
            ui.set_zoom_factor(self.preferences.scale_factor);
            self.has_initialized_zoom_factor = true;
        }

        // Set the region for the 3D viewport to reduce overdraw.
        Panel::top("top_panel").show(ui, |ui| menu_bar(self, ui));

        // Add windows here so they can overlap everything except the top panel.
        // We store some state in self to keep track of whether this should be left open.
        self.show_windows(ui, render_state);

        // Any changes in any file should trigger validation again.
        self.should_validate_models |= self.file_editors(ui, render_state);

        if self.show_left_panel {
            Panel::left("left_panel")
                .default_size(200.0)
                .show(ui, |ui| self.files_list(ui));
        }

        if self.show_bottom_panel {
            Panel::bottom("bottom panel").show(ui, |ui| self.bottom_panel(ui, render_state));
        }

        if self.show_right_panel {
            Panel::right("right panel")
                .default_size(450.0)
                .show(ui, |ui| self.right_panel(ui, render_state));
        }

        CentralPanel::default().show(ui, |ui| {
            if self.models.is_empty() {
                ui.centered_and_justified(|ui| {
                    let o = format_shortcut(&shortcut::OPEN_FOLDER);
                    let a = format_shortcut(&shortcut::ADD_FOLDER);
                    let text = format!(
                        "Drag and drop files or folders.\nOpen Folder {o}\n Add Folder {a}"
                    );
                    ui.label(text);
                });
            }
            // Show and handle the central 3D viewport.
            self.central_panel(ui, render_state, device, queue, wgpu_state);
        });

        if let Some(selection) = region_screenshot_overlay(ui.ctx(), &mut self.region_screenshot) {
            self.region_screenshot.pending = Some(PendingRegionCapture {
                selection,
                viewport: self.region_screenshot.viewport_rect,
            });
            ui.ctx().request_repaint();
        }
    }

    fn on_exit(&mut self) {
        let path = last_update_check_file();
        if let Err(e) = std::fs::write(&path, self.release_info.update_check_time.to_string()) {
            error!("Failed to write update check time to {path:?}: {e}");
        }

        self.preferences.write_to_file();
    }
}

fn open_editor<T: Editor>(
    ctx: &Context,
    model: &mut ModelFolderState,
    open_file_index: &mut Option<usize>,
    state: &mut T::EditorState,
    model_actions: &mut VecDeque<RenderAction>,
    selected_folder_index: usize,
    dark_mode: bool,
) -> bool {
    if let Some(response) = T::editor(ctx, model, open_file_index, state, dark_mode) {
        if let Some(index) = open_file_index {
            T::set_changed(&response, &mut model.changed, *index);

            if let Some(message) = response.message {
                match message {
                    crate::EditorMessage::SelectMesh {
                        mesh_object_name,
                        mesh_object_subindex,
                    } => {
                        model_actions.push_back(RenderAction::Model(
                            RenderModelAction::SelectMesh {
                                model_index: selected_folder_index,
                                mesh_object_name,
                                mesh_object_subindex,
                            },
                        ));
                    }
                }
            }
        }

        if !response.open {
            // Close the window.
            *open_file_index = None;
        }

        response.changed
    } else {
        false
    }
}

// TODO: Create a separate module for input handling?
fn handle_input(
    camera: &mut CameraState,
    input: &egui::InputState,
    viewport_height: f32,
    ui_contains_pointer: bool,
    allow_primary_drag: bool,
) -> bool {
    let mut moved = false;

    // Left/right mouse drag should start in the viewport but can end anywhere.
    // This allows more screen space for dragging even with a small viewport.
    if ui_contains_pointer {
        if allow_primary_drag && input.pointer.primary_pressed() {
            camera.is_mouse_primary_drag = true;
        }
        if input.pointer.secondary_pressed() {
            camera.is_mouse_secondary_drag = true;
        }
    }
    if !allow_primary_drag {
        camera.is_mouse_primary_drag = false;
    }
    if input.pointer.primary_released() {
        camera.is_mouse_primary_drag = false;
    }
    if input.pointer.secondary_released() {
        camera.is_mouse_secondary_drag = false;
    }

    // Assume zero deltas if no updates are needed.
    if camera.is_mouse_primary_drag {
        // Left click rotation.
        // Swap XY so that dragging left right rotates left right.
        let delta = input.pointer.delta();
        if delta != egui::Vec2::ZERO {
            camera.values.rotation_radians.x += delta.y * 0.01;
            camera.values.rotation_radians.y += delta.x * 0.01;
            moved = true;
        }
    }

    if camera.is_mouse_secondary_drag {
        // Right click panning.
        // Translate an equivalent distance in screen space based on the camera.
        // The viewport height and vertical field of view define the conversion.
        let fac =
            camera.values.fov_y_radians.sin() * camera.values.translation.z.abs() / viewport_height;

        // Negate y so that dragging up "drags" the model up.
        let delta = input.pointer.delta();
        if delta != egui::Vec2::ZERO {
            camera.values.translation.x += delta.x * fac;
            camera.values.translation.y -= delta.y * fac;
            moved = true;
        }
    }

    // Don't zoom when using the UI.
    if ui_contains_pointer {
        // Scale zoom speed with distance to make it easier to zoom out large scenes.
        let delta_z = input.smooth_scroll_delta.y * camera.values.translation.z.abs() * 0.002;
        if delta_z != 0.0 {
            // Clamp to prevent the user from zooming through the origin.
            camera.values.translation.z = (camera.values.translation.z + delta_z).min(-1.0);
            moved = true;
        }
    }

    // Keyboard panning.
    if input.key_down(egui::Key::ArrowLeft) {
        camera.values.translation.x += 0.25;
        moved = true;
    }
    if input.key_down(egui::Key::ArrowRight) {
        camera.values.translation.x -= 0.25;
        moved = true;
    }
    if input.key_down(egui::Key::ArrowUp) {
        camera.values.translation.y -= 0.25;
        moved = true;
    }
    if input.key_down(egui::Key::ArrowDown) {
        camera.values.translation.y += 0.25;
        moved = true;
    }

    moved
}

struct ViewportCallback {
    width: f32,
    height: f32,
    scale_factor: f32,
    draw_bone_names: bool,
    draw_lighting_names: bool,
    mvp_matrix: glam::Mat4,
    hidden_collisions: Vec<HashSet<u64>>,
}

impl CallbackTrait for ViewportCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let state: &mut RenderState = callback_resources.get_mut().unwrap();

        state.renderer.begin_render_models(
            egui_encoder,
            &state.render_models,
            state.shared_data.database(),
            &state.model_render_options,
        );

        let draw_bone_labels = state.model_render_options.draw_bones && self.draw_bone_names;
        let draw_light_labels =
            state.model_render_options.draw_lighting_vectors && self.draw_lighting_names;
        if draw_bone_labels || draw_light_labels {
            let mut labels = Vec::new();
            if draw_bone_labels {
                for model in &state.render_models {
                    for (name, transform) in model.bone_world_transforms() {
                        labels.push((name, transform.col(3).truncate()));
                    }
                }
            }
            if draw_light_labels {
                for gizmo in state.renderer.lighting_gizmos() {
                    labels.push((gizmo.name.clone(), gizmo.position));
                }
            }
            let label_refs: Vec<_> = labels.iter().map(|(n, p)| (n.as_str(), *p)).collect();
            state.bone_name_renderer.prepare_world_labels(
                device,
                queue,
                label_refs,
                self.width as u32,
                self.height as u32,
                self.mvp_matrix,
                18.0 * self.scale_factor,
            );
        }

        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        let state: &RenderState = callback_resources.get().unwrap();
        state.renderer.end_render_models(render_pass);

        for (render_model, hidden_collisions) in state
            .render_models
            .iter()
            .zip(self.hidden_collisions.iter())
        {
            state
                .renderer
                .render_swing(render_pass, render_model, hidden_collisions);
        }

        if (state.model_render_options.draw_bones && self.draw_bone_names)
            || (state.model_render_options.draw_lighting_vectors && self.draw_lighting_names)
        {
            state.bone_name_renderer.render(render_pass);
        }
    }
}

fn add_new_adjb(model: &mut ModelFolderState) {
    let mut adj = AdjData {
        entries: Vec::new(),
    };

    // Add any missing required entries.
    if let Some(modl) = model.model.find_modl()
        && let Some(mesh) = model.model.find_mesh()
    {
        // TODO: Should this consider all matl files?
        if let Some(matl) = model.model.find_matl() {
            for entry in matl
                .entries
                .iter()
                .filter(|e| e.material_label.contains("RENORMAL"))
            {
                for (mesh_index, mesh) in mesh.objects.iter().enumerate().filter(|(_, m)| {
                    modl.entries.iter().any(|e| {
                        e.mesh_object_name == m.name
                            && e.mesh_object_subindex == m.subindex
                            && e.material_label == entry.material_label
                    })
                }) {
                    adj.entries
                        .push(AdjEntryData::from_mesh_object(mesh_index, mesh));
                }
            }
        }
    }

    model.model.adjs.push(("model.adjb".to_owned(), Some(adj)));

    // Mark the new file as modified to prompt the user to save it.
    model.changed.adjs.push(true);
}

fn find_file_mut<'a, T>(files: &'a mut [(String, FileResult<T>)], name: &str) -> Option<&'a mut T> {
    if files.iter().any(|(f, d)| f == name && d.is_some()) {
        files
            .iter_mut()
            .find(|(f, _)| f == name)
            .and_then(|(_, m)| m.as_mut())
    } else {
        files.iter_mut().find_map(|(_, m)| m.as_mut())
    }
}

pub fn warning_icon_text(name: &str) -> RichText {
    RichText::new("⚠ ".to_string() + name).color(WARNING_COLOR)
}

pub fn display_validation_errors<'a, E>(ui: &mut Ui, errors: impl Iterator<Item = &'a E>)
where
    E: std::fmt::Display + 'a,
{
    for error in errors {
        ui.horizontal(|ui| {
            // TODO: Add severity levels?
            warning_icon(ui);
            ui.label(error.to_string());
        });
    }
}

fn mesh_list(app: &mut SsbhApp, ui: &mut Ui, render_state: &mut RenderState) {
    // Don't show non model folders like animation or texture folders.
    for (i, folder) in app
        .models
        .iter_mut()
        .enumerate()
        .filter(|(_, folder)| folder.is_model_folder())
    {
        let id = ui.make_persistent_id("meshlist").with(i);

        // Allow programmatically toggling the open state of each folder.
        let mut state = CollapsingState::load_with_default_open(ui, id, true);
        state.set_open(folder.is_meshlist_open);
        state
            .show_header(ui, |ui| {
                if let Some(render_model) = render_state.render_models.get_mut(i) {
                    render_model.is_selected |= ui
                        .add(EyeCheckBox::new(
                            &mut render_model.is_visible,
                            folder_display_name(folder),
                        ))
                        .hovered();
                }
            })
            .body(|ui| {
                // TODO: How to ensure the render models stay in sync with the model folder?
                if let Some(render_model) = render_state.render_models.get_mut(i) {
                    ui.add_enabled_ui(render_model.is_visible, |ui| {
                        // Indent without the vertical line.
                        ui.visuals_mut().widgets.noninteractive.bg_stroke.width = 0.0;
                        ui.spacing_mut().indent = 24.0;
                        ui.indent("indent", |ui| {
                            let entries = {
                                let names: Vec<&str> = render_model
                                    .meshes
                                    .iter()
                                    .map(|mesh| mesh.name.as_str())
                                    .collect();
                                mesh_list_entries(&names)
                            };
                            for entry in entries {
                                match entry {
                                    MeshListEntry::Single(index) => {
                                        let mesh = &mut render_model.meshes[index];
                                        mesh.is_selected |= ui
                                            .add(EyeCheckBox::new(&mut mesh.is_visible, &mesh.name))
                                            .hovered();
                                    }
                                    MeshListEntry::Group { label, indices } => {
                                        show_mesh_group(ui, i, render_model, &label, &indices);
                                    }
                                }
                            }
                        });
                    });
                }
            });
        let state = CollapsingState::load_with_default_open(ui, id, true);
        folder.is_meshlist_open = state.is_open();
    }
}

/// Smash visibility meshes repeat one object name per subindex, ending in this suffix.
const VIS_OBJ_SUFFIX: &str = "_VIS_O_OBJShape";

enum MeshListEntry {
    Single(usize),
    Group { label: String, indices: Vec<usize> },
}

fn mesh_key(name: &str) -> &str {
    name.strip_suffix(VIS_OBJ_SUFFIX).unwrap_or(name)
}

/// Longest mesh name that `key` extends, split on `_`.
/// `goku_ssj1` does not extend `goku_ssj`, because the next character is not `_`.
fn longest_prefix_parent<'a>(key: &str, keys: &HashSet<&'a str>) -> Option<&'a str> {
    let mut best: Option<&str> = None;
    for other in keys {
        let other = *other;
        if other != key
            && key.starts_with(other)
            && key[other.len()..].starts_with('_')
            && best
                .map(|current| other.len() > current.len())
                .unwrap_or(true)
        {
            best = Some(other);
        }
    }
    best
}

fn family_root<'a>(key: &'a str, parent: &HashMap<&'a str, &'a str>) -> &'a str {
    let mut current = key;
    while let Some(next) = parent.get(current) {
        current = *next;
    }
    current
}

/// Collapse a mesh with the meshes whose names extend it.
/// `goku_baseform_hair` and `goku_baseform_hair_FLIP` join `goku_baseform`.
/// The group is placed at the first mesh in that family. A name with no relatives stays one row.
fn mesh_list_entries(names: &[&str]) -> Vec<MeshListEntry> {
    let keys: Vec<&str> = names.iter().copied().map(mesh_key).collect();
    let key_set: HashSet<&str> = keys.iter().copied().collect();

    let mut parent: HashMap<&str, &str> = HashMap::new();
    for key in &key_set {
        if let Some(prefix) = longest_prefix_parent(key, &key_set) {
            parent.insert(key, prefix);
        }
    }

    let mut families: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, key) in keys.iter().enumerate() {
        families.entry(family_root(key, &parent)).or_default().push(index);
    }

    let mut emitted = HashSet::new();
    let mut entries = Vec::new();
    for key in &keys {
        let root = family_root(key, &parent);
        if !emitted.insert(root) {
            continue;
        }
        let indices = families.remove(root).unwrap_or_default();
        if indices.len() == 1 {
            entries.push(MeshListEntry::Single(indices[0]));
        } else {
            entries.push(MeshListEntry::Group {
                label: root.to_string(),
                indices,
            });
        }
    }
    entries
}

fn show_mesh_group(
    ui: &mut Ui,
    folder_index: usize,
    render_model: &mut RenderModel,
    label: &str,
    indices: &[usize],
) {
    let id = ui
        .make_persistent_id("meshgroup")
        .with(folder_index)
        .with(label);
    let state = CollapsingState::load_with_default_open(ui, id, false);

    // Open while any mesh in the group is showing. A click writes that state onto every mesh.
    let mut group_visible = indices
        .iter()
        .any(|&index| render_model.meshes[index].is_visible);
    let mut toggled = false;
    let mut hovered = false;
    let header = state.show_header(ui, |ui| {
        let response = ui.add(EyeCheckBox::new(&mut group_visible, label));
        toggled = response.changed();
        hovered = response.hovered();
    });
    if toggled {
        for &index in indices {
            render_model.meshes[index].is_visible = group_visible;
        }
    }
    if hovered {
        for &index in indices {
            render_model.meshes[index].is_selected = true;
        }
    }

    header.body(|ui| {
        ui.visuals_mut().widgets.noninteractive.bg_stroke.width = 0.0;
        ui.spacing_mut().indent = 18.0;
        ui.indent(id, |ui| {
            for &index in indices {
                let mesh = &mut render_model.meshes[index];
                mesh.is_selected |= ui
                    .add(EyeCheckBox::new(&mut mesh.is_visible, &mesh.name))
                    .hovered();
            }
        });
    });
}

fn log_level_icon(ui: &mut Ui, level: &log::Level) {
    match level {
        log::Level::Error => {
            error_icon(ui);
        }
        log::Level::Warn => {
            warning_icon(ui);
        }
        log::Level::Info => (),
        log::Level::Debug => (),
        log::Level::Trace => (),
    }
}

fn next_playback_frame(
    current_frame: f32,
    time_since_last_frame: Duration,
    final_frame_index: f32,
    playback_speed: f32,
    should_loop: bool,
    whole_frames: bool,
    whole_frame_remainder: &mut f32,
) -> f32 {
    if !whole_frames {
        *whole_frame_remainder = 0.0;
        return next_frame(
            current_frame,
            time_since_last_frame,
            final_frame_index,
            playback_speed,
            should_loop,
        );
    }

    // Keep leftover time so we still advance at 60 fps without interpolating poses.
    *whole_frame_remainder +=
        current_frame.fract() + time_since_last_frame.as_secs_f32() * 60.0 * playback_speed;
    let steps = whole_frame_remainder.floor();
    *whole_frame_remainder -= steps;

    let mut frame = current_frame.floor() + steps;
    if frame > final_frame_index && should_loop {
        frame = if final_frame_index > 0.0 {
            frame.rem_euclid(final_frame_index).floor()
        } else {
            0.0
        };
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::{MeshListEntry, mesh_list_entries};

    #[test]
    fn similar_vis_names_join_the_shorter_mesh_group() {
        let names = [
            "body_VIS_O_OBJShape",
            "goku_baseform_VIS_O_OBJShape",
            "goku_baseform_VIS_O_OBJShape",
            "chest_VIS_O_OBJShape",
            "goku_baseform_hair_VIS_O_OBJShape",
            "goku_baseform_VIS_O_OBJShape",
            "goku_baseform_hair_FLIP_VIS_O_OBJShape",
            "sword",
            "goku_ssj_VIS_O_OBJShape",
            "goku_ssj1_VIS_O_OBJShape",
            "goku_ssj1_hair_VIS_O_OBJShape",
        ];

        let entries = mesh_list_entries(&names);

        assert!(matches!(entries[0], MeshListEntry::Single(0)));
        match &entries[1] {
            MeshListEntry::Group { label, indices } => {
                assert_eq!(label, "goku_baseform");
                assert_eq!(indices, &[1, 2, 4, 5, 6]);
            }
            MeshListEntry::Single(_) => {
                panic!("expected goku_baseform to include the hair meshes")
            }
        }
        assert!(matches!(entries[2], MeshListEntry::Single(3)));
        assert!(matches!(entries[3], MeshListEntry::Single(7)));
        assert!(matches!(entries[4], MeshListEntry::Single(8)));
        match &entries[5] {
            MeshListEntry::Group { label, indices } => {
                assert_eq!(label, "goku_ssj1");
                assert_eq!(indices, &[9, 10]);
            }
            MeshListEntry::Single(_) => panic!("expected goku_ssj1_hair inside goku_ssj1"),
        }
        assert_eq!(entries.len(), 6);
    }
}
