use ssbh_wgpu::{
    CameraTransforms, SsbhRenderer,
    animation::{AnimatedBone, AnimationTransforms, animate_skel_inner, camera::animate_camera},
};

use crate::{CameraState, CameraValues, RenderState};

use super::SsbhApp;

impl SsbhApp {
    pub fn refresh_render_state(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        render_state: &mut RenderState,
        width: f32,
        height: f32,
        scale_factor: f32,
    ) {
        // TODO: Load models on a separate thread to avoid freezing the UI.
        // TODO: Just take the entire app as a parameter?
        render_state.update(
            device,
            queue,
            &self.models,
            &mut self.render_actions,
            &self.ui_state.stage_lighting,
            &self.camera_state,
            self.preferences.autohide_expressions,
            self.preferences.autohide_ink_meshes,
            self.animation_state.current_frame,
            self.preferences.viewport_color,
        );

        // Keep each render model's world offset in sync with its folder.
        // Render models reset to the identity transform when rebuilt, so this
        // reapplies the move tool offsets after refreshes without redundant writes.
        for (render_model, model) in render_state
            .render_models
            .iter_mut()
            .zip(self.models.iter())
        {
            let transform = model.viewport_transform();
            if render_model.model_transform() != transform {
                render_model.set_model_transform(queue, transform);
            }
        }

        // TODO: Does this need to be updated every frame?
        update_camera(
            queue,
            &mut render_state.renderer,
            &mut self.camera_state,
            width,
            height,
            scale_factor,
        );

        // Keep a loaded camera anim applied even when playback is paused.
        // Hovering the viewport causes a repaint that would otherwise replace
        // the animated camera with the default viewport camera.
        if render_state.camera_anim.is_some() && !self.camera_state.user_moved_camera {
            self.animate_viewport_camera(render_state, queue, width, height, scale_factor);
        }

        if self.should_validate_models {
            // Folders can be validated independently from one another.
            for model in &mut self.models {
                model.validate(&render_state.shared_data)
            }
            self.should_validate_models = false;
        }

        if self.swing_state.should_update_swing {
            for ((render_model, prc_index), model) in render_state
                .render_models
                .iter_mut()
                .zip(self.swing_state.selected_swing_folders.iter())
                .zip(self.models.iter())
            {
                if let Some(swing_prc) = prc_index
                    .and_then(|prc_index| self.models.get(prc_index))
                    .and_then(|m| m.swing_prc.as_ref())
                {
                    render_model.recreate_swing_collisions(
                        device,
                        swing_prc,
                        model.model.find_skel(),
                    );
                }
            }
            self.swing_state.previews.clear();
            self.animation_state.should_update_animations = true;
            self.swing_state.should_update_swing = false;
        }

        if self.animation_state.is_playing || self.animation_state.should_update_animations {
            render_state
                .renderer
                .update_current_frame(queue, self.animation_state.current_frame);
            render_state.animate_lighting(queue, self.animation_state.current_frame);
            self.animate_models(queue, render_state);
            self.animation_state.should_update_animations = false;
        }
    }

    pub(crate) fn animate_viewport_camera(
        &mut self,
        render_state: &mut RenderState,
        queue: &wgpu::Queue,
        width: f32,
        height: f32,
        scale_factor: f32,
    ) {
        if let Some(anim) = &render_state.camera_anim
            && let Some(values) = animate_camera(
                anim,
                ssbh_wgpu::animation::sample_frame(
                    self.animation_state.current_frame,
                    anim.final_frame_index,
                    self.animation_state.should_loop,
                ),
                self.camera_state.values.fov_y_radians,
                self.camera_state.values.near_clip,
                self.camera_state.values.far_clip,
            )
        {
            let transforms = values.to_transforms(width as u32, height as u32, scale_factor);
            render_state.renderer.update_camera(queue, transforms);

            // Apply the animation values to the viewport camera.
            // This reduces "snapping" when moving the camera while paused.
            // These changes won't take effect unless the user actually moves the camera.
            // Decomposition is necessary to account for different transform orders.
            let (_, r, t) = transforms.model_view_matrix.to_scale_rotation_translation();
            self.camera_state.values.translation = t;
            self.camera_state.values.rotation_radians = r.to_euler(glam::EulerRot::XYZ).into();
            self.camera_state.values.fov_y_radians = values.fov_y_radians;
            self.camera_state.mvp_matrix = transforms.mvp_matrix;
        }
    }

    pub fn prepare_capture_view(
        &mut self,
        render_state: &mut RenderState,
        queue: &wgpu::Queue,
        width: f32,
        height: f32,
    ) {
        update_camera(
            queue,
            &mut render_state.renderer,
            &mut self.camera_state,
            width,
            height,
            1.0,
        );
        self.animate_viewport_camera(render_state, queue, width, height, 1.0);
        self.animate_models(queue, render_state);
    }

    pub fn animate_models(&mut self, queue: &wgpu::Queue, render_state: &mut RenderState) {
        if !self.animation_state.is_playing && self.animation_state.should_update_animations {
            self.swing_state.previews.clear();
        }
        let animate_helper_bones = self.animation_state.animate_helper_bones;
        let animate_swing_bones = self.animation_state.animate_swing_bones;

        for ((render_model, model), model_animations) in render_state
            .render_models
            .iter_mut()
            .zip(self.models.iter())
            .zip(self.animation_state.animations.iter())
        {
            let animations = enabled_animations(model_animations, &self.models);

            render_model.apply_anims_with_skel_edit(
                queue,
                animations.motion.iter().copied(),
                animations.visibility.iter().copied(),
                model_skel(model),
                model_matl(model),
                model_hlpb(model, self.enable_helper_bones),
                &render_state.shared_data,
                self.animation_state.current_frame,
                self.animation_state.should_loop,
                |bones| skip_prefixed_bone_anims(bones, animate_helper_bones, animate_swing_bones),
            );
        }

        let thrown_targets = self.collect_thrown_targets(render_state);
        for (victim_index, target_world) in thrown_targets {
            let Some(victim_render) = render_state.render_models.get_mut(victim_index) else {
                continue;
            };
            let Some(victim_model) = self.models.get(victim_index) else {
                continue;
            };
            let Some(victim_skel) = victim_model.model.find_skel() else {
                continue;
            };
            let Some(rot_index) = bone_index(victim_render, THROWN_VICTIM_BONE) else {
                continue;
            };

            let model_animations = match self.animation_state.animations.get(victim_index) {
                Some(anims) => anims,
                None => continue,
            };
            let animations = enabled_animations(model_animations, &self.models);

            victim_render.apply_anims_with_skel_edit(
                queue,
                animations.motion.iter().copied(),
                animations.visibility.iter().copied(),
                Some(victim_skel),
                model_matl(victim_model),
                model_hlpb(victim_model, self.enable_helper_bones),
                &render_state.shared_data,
                self.animation_state.current_frame,
                self.animation_state.should_loop,
                |bones| {
                    constrain_bone_to_world(bones, victim_skel, rot_index, target_world);
                    skip_prefixed_bone_anims(bones, animate_helper_bones, animate_swing_bones)
                },
            );
        }
        if self.swing_state.preview_enabled {
            for (i, (render_model, model)) in render_state
                .render_models
                .iter_mut()
                .zip(&self.models)
                .enumerate()
            {
                let Some(prc) = self
                    .swing_state
                    .selected_swing_folders
                    .get(i)
                    .copied()
                    .flatten()
                    .and_then(|index| self.models.get(index))
                    .and_then(|model| model.swing_prc.as_ref())
                else {
                    continue;
                };
                let Some(skel) = model.model.find_skel() else {
                    continue;
                };
                let preview = self.swing_state.previews.entry(i).or_default();
                render_model.apply_world_transform_edits(queue, Some(skel), |worlds| {
                    preview.apply(prc, skel, self.animation_state.current_frame, worlds);
                });
            }
        }
    }

    fn collect_thrown_targets(&self, render_state: &RenderState) -> Vec<(usize, glam::Mat4)> {
        self.thrown_link_state
            .attacker_model
            .iter()
            .enumerate()
            .filter_map(|(victim_index, attacker_index)| {
                let attacker_index = (*attacker_index)?;
                let attacker_render = render_state.render_models.get(attacker_index)?;
                let victim_render = render_state.render_models.get(victim_index)?;

                let throw_index = bone_index(attacker_render, THROWN_ATTACKER_BONE)?;
                let _rot_index = bone_index(victim_render, THROWN_VICTIM_BONE)?;

                let attacker_throw = attacker_render.skeleton_bone_world_transform(throw_index);
                let scene = attacker_render.model_transform() * attacker_throw;
                let victim_target = victim_render.model_transform().inverse() * scene;

                Some((victim_index, victim_target))
            })
            .collect()
    }
}

const THROWN_VICTIM_BONE: &str = "rot";
const THROWN_ATTACKER_BONE: &str = "throw";

struct EnabledAnims<'a> {
    motion: Vec<&'a ssbh_data::anim_data::AnimData>,
    visibility: Vec<&'a ssbh_data::anim_data::AnimData>,
}

fn enabled_animations<'a>(
    model_animations: &'a [crate::AnimationSlot],
    models: &'a [crate::ModelFolderState],
) -> EnabledAnims<'a> {
    let mut motion = Vec::new();
    let mut visibility = Vec::new();
    for slot in model_animations.iter().filter(|slot| slot.is_enabled) {
        let Some(anim) = slot
            .animation
            .and_then(|anim_index| anim_index.get_animation(models))
            .and_then(|(_, anim)| anim.as_ref())
        else {
            continue;
        };
        if slot.visibility_only {
            visibility.push(anim);
        } else {
            motion.push(anim);
        }
    }
    EnabledAnims { motion, visibility }
}

fn model_skel(model: &crate::ModelFolderState) -> Option<&ssbh_data::skel_data::SkelData> {
    model.model.find_skel()
}

fn model_matl(model: &crate::ModelFolderState) -> Option<&ssbh_data::matl_data::MatlData> {
    model.model.find_matl()
}

fn model_hlpb(
    model: &crate::ModelFolderState,
    enable_helper_bones: bool,
) -> Option<&ssbh_data::hlpb_data::HlpbData> {
    if !enable_helper_bones {
        return None;
    }

    model
        .model
        .hlpbs
        .iter()
        .find(|(f, _)| f == "model.nuhlpb")
        .and_then(|(_, m)| m.as_ref())
}

fn bone_index(render_model: &ssbh_wgpu::RenderModel, bone_name: &str) -> Option<usize> {
    render_model
        .bone_names()
        .iter()
        .position(|name| name.eq_ignore_ascii_case(bone_name))
}

fn constrain_bone_to_world(
    bones: &mut [(usize, AnimatedBone)],
    skel: &ssbh_data::skel_data::SkelData,
    bone_index: usize,
    target_world: glam::Mat4,
) {
    let mut sampled = AnimationTransforms::from_skel(skel);
    animate_skel_inner(&mut sampled, bones, &skel.bones, None);

    let parent_world = skel.bones[bone_index]
        .parent_index
        .map(|parent| sampled.world_transforms[parent as usize])
        .unwrap_or(glam::Mat4::IDENTITY);

    let local = parent_world.inverse() * target_world;
    let (scale, rotation, translation) = local.to_scale_rotation_translation();

    if let Some((_, bone)) = bones.iter_mut().find(|(i, _)| *i == bone_index) {
        bone.set_current_trs(translation, rotation, scale);
    }
}

fn skip_prefixed_bone_anims(
    bones: &mut [(usize, AnimatedBone)],
    animate_helper_bones: bool,
    animate_swing_bones: bool,
) -> Vec<String> {
    let mut skip_hlpb = Vec::new();
    for (_, bone) in bones.iter_mut() {
        let name = bone.name().to_string();
        let skip = (!animate_helper_bones && name.starts_with("H_"))
            || (!animate_swing_bones && name.starts_with("S_"));
        if skip {
            let (translation, rotation, scale) = bone.rest_trs();
            bone.set_current_trs(translation, rotation, scale);
            skip_hlpb.push(name);
        }
    }
    skip_hlpb
}

pub fn update_camera(
    queue: &wgpu::Queue,
    renderer: &mut SsbhRenderer,
    camera_state: &mut CameraState,
    width: f32,
    height: f32,
    scale_factor: f32,
) {
    let (camera_pos, model_view_matrix, projection_matrix, mvp_matrix) =
        calculate_mvp(width, height, &camera_state.values);
    let transforms = CameraTransforms {
        model_view_matrix,
        mvp_matrix,
        projection_matrix,
        mvp_inv_matrix: mvp_matrix.inverse(),
        camera_pos,
        screen_dimensions: glam::Vec4::new(width, height, scale_factor, 0.0),
    };
    renderer.update_camera(queue, transforms);

    // Needed for bone name rendering.
    camera_state.mvp_matrix = mvp_matrix;
}

// TODO: Separate module for camera + input handling?
pub fn calculate_mvp(
    width: f32,
    height: f32,
    camera_values: &CameraValues,
) -> (glam::Vec4, glam::Mat4, glam::Mat4, glam::Mat4) {
    let aspect = width / height;

    let rotation = glam::Mat4::from_euler(
        glam::EulerRot::XYZ,
        camera_values.rotation_radians.x,
        camera_values.rotation_radians.y,
        camera_values.rotation_radians.z,
    );
    let model_view_matrix = glam::Mat4::from_translation(camera_values.translation) * rotation;
    let projection_matrix = glam::Mat4::perspective_rh(
        camera_values.fov_y_radians,
        aspect,
        camera_values.near_clip,
        camera_values.far_clip,
    );

    let camera_pos = model_view_matrix.inverse().col(3);

    (
        camera_pos,
        model_view_matrix,
        projection_matrix,
        projection_matrix * model_view_matrix,
    )
}
