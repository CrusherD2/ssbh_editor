use crate::{AnimationIndex, AnimationSlot, ModelFolderState};
use ssbh_data::{
    Vector4,
    anim_data::{GroupData, GroupType, NodeData, TrackData, TrackValues, UvTransform},
    matl_data::ParamId,
};
use ssbh_wgpu::animation::sample_frame;
use std::{collections::HashMap, path::Path};

/// A material parameter currently driven by a loaded animation.
#[derive(Debug, Clone)]
pub struct AnimatedMaterialParam {
    pub anim_index: AnimationIndex,
    pub anim_name: String,
    pub value: AnimatedParamValue,
}

#[derive(Debug, Clone)]
pub struct MaterialAnimTarget {
    pub anim_index: AnimationIndex,
    pub anim_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnimatedParamValue {
    Vector4(Vector4),
    Float(f32),
    Boolean(bool),
}

#[derive(Debug, Clone)]
pub struct MaterialAnimEdit {
    pub anim_index: AnimationIndex,
    pub material_label: String,
    pub param_id: String,
    pub value: AnimatedParamValue,
    pub create_track: bool,
}

impl MaterialAnimEdit {
    pub fn update(
        anim_index: AnimationIndex,
        material_label: String,
        param_id: String,
        value: AnimatedParamValue,
    ) -> Self {
        Self {
            anim_index,
            material_label,
            param_id,
            value,
            create_track: false,
        }
    }

    pub fn keyframe(
        anim_index: AnimationIndex,
        material_label: String,
        param_id: String,
        value: AnimatedParamValue,
    ) -> Self {
        Self {
            anim_index,
            material_label,
            param_id,
            value,
            create_track: true,
        }
    }
}

/// Overlay of animated material values keyed by `(material_label, param_id)`.
#[derive(Debug, Clone, Default)]
pub struct MaterialAnimOverlay {
    params: HashMap<(String, String), AnimatedMaterialParam>,
}

impl MaterialAnimOverlay {
    pub fn get(&self, material_label: &str, param_id: ParamId) -> Option<&AnimatedMaterialParam> {
        self.params
            .get(&(material_label.to_string(), param_id.to_string()))
    }

    pub fn is_empty(&self) -> bool {
        self.params.is_empty()
    }

    pub fn unique_anims(&self) -> Vec<AnimationIndex> {
        let mut anims: Vec<_> = self.params.values().map(|p| p.anim_index).collect();
        anims.sort_by_key(|a| (a.folder_index, a.anim_index));
        anims.dedup();
        anims
    }
}

pub fn collect_overlay(
    model_slots: &[AnimationSlot],
    models: &[ModelFolderState],
    current_frame: f32,
    should_loop: bool,
) -> MaterialAnimOverlay {
    let mut overlay = MaterialAnimOverlay::default();

    for slot in slots_in_apply_order(model_slots) {
        let Some(anim_index) = slot.animation else {
            continue;
        };
        let Some((anim_name, Some(anim))) = anim_index.get_animation(models) else {
            continue;
        };

        let frame = sample_frame(current_frame, anim.final_frame_index, should_loop);
        let display_name = anim_display_name(anim_name);

        for group in &anim.groups {
            if group.group_type != GroupType::Material {
                continue;
            }
            for node in &group.nodes {
                for track in &node.tracks {
                    let Some(value) = sample_track_value(&track.values, frame) else {
                        continue;
                    };
                    overlay.params.insert(
                        (node.name.clone(), track.name.clone()),
                        AnimatedMaterialParam {
                            anim_index,
                            anim_name: display_name.to_string(),
                            value,
                        },
                    );
                }
            }
        }
    }

    overlay
}

pub fn last_enabled_anim(
    model_slots: &[AnimationSlot],
    models: &[ModelFolderState],
) -> Option<MaterialAnimTarget> {
    let mut target = None;
    for slot in slots_in_apply_order(model_slots) {
        let Some(anim_index) = slot.animation else {
            continue;
        };
        let Some((anim_name, Some(_))) = anim_index.get_animation(models) else {
            continue;
        };
        target = Some(MaterialAnimTarget {
            anim_index,
            anim_name: anim_display_name(anim_name).to_string(),
        });
    }
    target
}

/// Motion slots first, then visibility slots, matching how the viewport layers them.
fn slots_in_apply_order(model_slots: &[AnimationSlot]) -> impl Iterator<Item = &AnimationSlot> {
    model_slots
        .iter()
        .filter(|slot| slot.is_enabled && !slot.visibility_only)
        .chain(
            model_slots
                .iter()
                .filter(|slot| slot.is_enabled && slot.visibility_only),
        )
}

pub fn apply_edit(
    models: &mut [ModelFolderState],
    edit: &MaterialAnimEdit,
    current_frame: f32,
    should_loop: bool,
) -> bool {
    let Some((_, Some(anim))) = edit.anim_index.get_animation_mut(models) else {
        return false;
    };

    let frame = sample_frame(current_frame, anim.final_frame_index, should_loop);
    let frame_count = track_frame_count(anim.final_frame_index);
    apply_edit_to_anim(anim, edit, frame, frame_count)
}

fn apply_edit_to_anim(
    anim: &mut ssbh_data::anim_data::AnimData,
    edit: &MaterialAnimEdit,
    frame: f32,
    frame_count: usize,
) -> bool {
    if edit.create_track {
        ensure_material_track(anim, &edit.material_label, &edit.param_id, edit.value);
    }

    let mut changed = false;
    for group in &mut anim.groups {
        if group.group_type != GroupType::Material {
            continue;
        }
        for node in &mut group.nodes {
            if node.name != edit.material_label {
                continue;
            }
            for track in &mut node.tracks {
                if track.name != edit.param_id {
                    continue;
                }
                changed |= write_track_value(
                    &mut track.values,
                    frame,
                    edit.value,
                    edit.create_track.then_some(frame_count),
                );
            }
        }
    }

    changed
}

fn ensure_material_track(
    anim: &mut ssbh_data::anim_data::AnimData,
    material_label: &str,
    param_id: &str,
    value: AnimatedParamValue,
) {
    let group = match anim
        .groups
        .iter()
        .position(|group| group.group_type == GroupType::Material)
    {
        Some(index) => &mut anim.groups[index],
        None => {
            anim.groups.push(GroupData {
                group_type: GroupType::Material,
                nodes: Vec::new(),
            });
            anim.groups.last_mut().unwrap()
        }
    };

    let node = match group
        .nodes
        .iter()
        .position(|node| node.name == material_label)
    {
        Some(index) => &mut group.nodes[index],
        None => {
            group.nodes.push(NodeData {
                name: material_label.to_string(),
                tracks: Vec::new(),
            });
            group.nodes.last_mut().unwrap()
        }
    };

    if node.tracks.iter().any(|track| track.name == param_id) {
        return;
    }

    node.tracks.push(TrackData {
        name: param_id.to_string(),
        compensate_scale: false,
        transform_flags: Default::default(),
        values: match value {
            AnimatedParamValue::Vector4(v) => TrackValues::Vector4(vec![v]),
            AnimatedParamValue::Float(v) => TrackValues::Float(vec![v]),
            AnimatedParamValue::Boolean(v) => TrackValues::Boolean(vec![v]),
        },
    });
}

fn track_frame_count(final_frame_index: f32) -> usize {
    (final_frame_index.floor() as usize)
        .saturating_add(1)
        .max(1)
}

pub fn save_animation(models: &[ModelFolderState], anim_index: AnimationIndex) -> bool {
    let Some(model) = models.get(anim_index.folder_index) else {
        return false;
    };
    let Some((name, Some(anim))) = model.model.anims.get(anim_index.anim_index) else {
        return false;
    };
    crate::save_file(anim, model.save_folder_for(name), name)
}

pub fn mark_anim_changed(models: &mut [ModelFolderState], anim_index: AnimationIndex) {
    if let Some(model) = models.get_mut(anim_index.folder_index)
        && let Some(changed) = model.changed.anims.get_mut(anim_index.anim_index)
    {
        *changed = true;
    }
}

pub fn clear_anim_changed(models: &mut [ModelFolderState], anim_index: AnimationIndex) {
    if let Some(model) = models.get_mut(anim_index.folder_index)
        && let Some(changed) = model.changed.anims.get_mut(anim_index.anim_index)
    {
        *changed = false;
    }
}

fn anim_display_name(file_name: &str) -> &str {
    Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name)
}

fn sample_track_value(values: &TrackValues, frame: f32) -> Option<AnimatedParamValue> {
    match values {
        TrackValues::Vector4(v) if !v.is_empty() => {
            Some(AnimatedParamValue::Vector4(lerp_copy(v, frame, lerp_vec4)))
        }
        TrackValues::Float(v) if !v.is_empty() => {
            Some(AnimatedParamValue::Float(lerp_copy(v, frame, |a, b, f| {
                a * (1.0 - f) + b * f
            })))
        }
        TrackValues::Boolean(v) if !v.is_empty() => {
            Some(AnimatedParamValue::Boolean(frame_index_value(v, frame)))
        }
        TrackValues::UvTransform(v) if !v.is_empty() => Some(AnimatedParamValue::Vector4(
            uv_to_vector4(lerp_copy(v, frame, lerp_uv)),
        )),
        _ => None,
    }
}

fn write_track_value(
    values: &mut TrackValues,
    frame: f32,
    value: AnimatedParamValue,
    expand_to: Option<usize>,
) -> bool {
    match (values, value) {
        (TrackValues::Vector4(v), AnimatedParamValue::Vector4(new_value)) => {
            if let Some(len) = expand_to {
                expand_vec(v, len, new_value);
            }
            let Some(i) = write_index(v.len(), frame) else {
                return false;
            };
            v[i] = new_value;
            true
        }
        (TrackValues::Float(v), AnimatedParamValue::Float(new_value)) => {
            if let Some(len) = expand_to {
                expand_vec(v, len, new_value);
            }
            let Some(i) = write_index(v.len(), frame) else {
                return false;
            };
            v[i] = new_value;
            true
        }
        (TrackValues::Boolean(v), AnimatedParamValue::Boolean(new_value)) => {
            if let Some(len) = expand_to {
                expand_vec(v, len, new_value);
            }
            let Some(i) = write_index(v.len(), frame) else {
                return false;
            };
            v[i] = new_value;
            true
        }
        (TrackValues::UvTransform(v), AnimatedParamValue::Vector4(new_value)) => {
            let fill = UvTransform {
                scale_u: new_value.x,
                scale_v: new_value.y,
                rotation: 0.0,
                translate_u: new_value.z,
                translate_v: new_value.w,
            };
            if let Some(len) = expand_to {
                expand_vec(v, len, fill);
            }
            let Some(i) = write_index(v.len(), frame) else {
                return false;
            };
            v[i].scale_u = new_value.x;
            v[i].scale_v = new_value.y;
            v[i].translate_u = new_value.z;
            v[i].translate_v = new_value.w;
            true
        }
        _ => false,
    }
}

fn expand_vec<T: Clone>(values: &mut Vec<T>, len: usize, fill: T) {
    if values.is_empty() {
        values.resize(len.max(1), fill);
    } else if values.len() < len {
        let last = values.last().cloned().unwrap();
        values.resize(len, last);
    }
}

fn write_index(len: usize, frame: f32) -> Option<usize> {
    if len == 0 {
        None
    } else {
        Some((frame.floor() as usize).clamp(0, len - 1))
    }
}

fn frame_index_value<T: Copy>(values: &[T], frame: f32) -> T {
    let i = (frame.floor() as usize).clamp(0, values.len().saturating_sub(1));
    values[i]
}

fn lerp_copy<T: Copy>(values: &[T], frame: f32, lerp: impl Fn(T, T, f32) -> T) -> T {
    let current = (frame.floor() as usize).clamp(0, values.len().saturating_sub(1));
    let next = (frame.ceil() as usize).clamp(0, values.len().saturating_sub(1));
    let factor = frame.fract();
    lerp(values[current], values[next], factor)
}

fn lerp_vec4(a: Vector4, b: Vector4, factor: f32) -> Vector4 {
    Vector4::new(
        a.x * (1.0 - factor) + b.x * factor,
        a.y * (1.0 - factor) + b.y * factor,
        a.z * (1.0 - factor) + b.z * factor,
        a.w * (1.0 - factor) + b.w * factor,
    )
}

fn lerp_uv(a: UvTransform, b: UvTransform, factor: f32) -> UvTransform {
    UvTransform {
        scale_u: a.scale_u * (1.0 - factor) + b.scale_u * factor,
        scale_v: a.scale_v * (1.0 - factor) + b.scale_v * factor,
        rotation: a.rotation * (1.0 - factor) + b.rotation * factor,
        translate_u: a.translate_u * (1.0 - factor) + b.translate_u * factor,
        translate_v: a.translate_v * (1.0 - factor) + b.translate_v * factor,
    }
}

fn uv_to_vector4(uv: UvTransform) -> Vector4 {
    Vector4::new(uv.scale_u, uv.scale_v, uv.translate_u, uv.translate_v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssbh_data::anim_data::{GroupData, NodeData, TrackData};

    fn vector_track(name: &str, values: Vec<Vector4>) -> TrackData {
        TrackData {
            name: name.to_string(),
            compensate_scale: false,
            transform_flags: Default::default(),
            values: TrackValues::Vector4(values),
        }
    }

    #[test]
    fn write_vector4_at_frame() {
        let mut values = TrackValues::Vector4(vec![
            Vector4::new(0.0, 0.0, 0.0, 0.0),
            Vector4::new(1.0, 1.0, 1.0, 1.0),
        ]);
        assert!(write_track_value(
            &mut values,
            1.2,
            AnimatedParamValue::Vector4(Vector4::new(0.5, 0.25, 0.0, 1.0)),
            None,
        ));
        let TrackValues::Vector4(v) = values else {
            panic!("expected vector track");
        };
        assert_eq!(v[1], Vector4::new(0.5, 0.25, 0.0, 1.0));
        assert_eq!(v[0], Vector4::new(0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn sample_interpolates_vector4() {
        let values = TrackValues::Vector4(vec![
            Vector4::new(0.0, 0.0, 0.0, 0.0),
            Vector4::new(1.0, 1.0, 1.0, 1.0),
        ]);
        let AnimatedParamValue::Vector4(v) = sample_track_value(&values, 0.5).unwrap() else {
            panic!("expected vector");
        };
        assert!((v.x - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn unique_anims_dedupes() {
        let mut overlay = MaterialAnimOverlay::default();
        let index = AnimationIndex {
            folder_index: 0,
            anim_index: 2,
        };
        overlay.params.insert(
            ("hair".into(), "CustomVector13".into()),
            AnimatedMaterialParam {
                anim_index: index,
                anim_name: "wait".into(),
                value: AnimatedParamValue::Vector4(Vector4::new(1.0, 1.0, 1.0, 1.0)),
            },
        );
        overlay.params.insert(
            ("hair".into(), "CustomVector31".into()),
            AnimatedMaterialParam {
                anim_index: index,
                anim_name: "wait".into(),
                value: AnimatedParamValue::Vector4(Vector4::new(1.0, 1.0, 0.0, 0.0)),
            },
        );
        assert_eq!(overlay.unique_anims(), vec![index]);
    }

    #[test]
    fn add_keyframe_creates_material_track() {
        let mut anim = ssbh_data::anim_data::AnimData {
            major_version: 2,
            minor_version: 0,
            final_frame_index: 2.0,
            groups: Vec::new(),
        };
        let edit = MaterialAnimEdit::keyframe(
            AnimationIndex {
                folder_index: 0,
                anim_index: 0,
            },
            "body".into(),
            "CustomVector13".into(),
            AnimatedParamValue::Vector4(Vector4::new(0.2, 0.4, 0.6, 1.0)),
        );
        assert!(apply_edit_to_anim(&mut anim, &edit, 1.0, 3));
        assert_eq!(anim.groups[0].group_type, GroupType::Material);
        assert_eq!(anim.groups[0].nodes[0].name, "body");
        let TrackValues::Vector4(values) = &anim.groups[0].nodes[0].tracks[0].values else {
            panic!("expected vector track");
        };
        assert_eq!(values.len(), 3);
        assert_eq!(values[0], Vector4::new(0.2, 0.4, 0.6, 1.0));
        assert_eq!(values[1], Vector4::new(0.2, 0.4, 0.6, 1.0));
    }

    #[test]
    fn add_keyframe_expands_constant_track() {
        let mut anim = ssbh_data::anim_data::AnimData {
            major_version: 2,
            minor_version: 0,
            final_frame_index: 2.0,
            groups: vec![GroupData {
                group_type: GroupType::Material,
                nodes: vec![NodeData {
                    name: "hair".into(),
                    tracks: vec![vector_track(
                        "CustomVector13",
                        vec![Vector4::new(1.0, 0.0, 0.0, 1.0)],
                    )],
                }],
            }],
        };
        let edit = MaterialAnimEdit::keyframe(
            AnimationIndex {
                folder_index: 0,
                anim_index: 0,
            },
            "hair".into(),
            "CustomVector13".into(),
            AnimatedParamValue::Vector4(Vector4::new(0.0, 1.0, 0.0, 1.0)),
        );
        assert!(apply_edit_to_anim(&mut anim, &edit, 2.0, 3));
        let TrackValues::Vector4(values) = &anim.groups[0].nodes[0].tracks[0].values else {
            panic!("expected vector track");
        };
        assert_eq!(values[0], Vector4::new(1.0, 0.0, 0.0, 1.0));
        assert_eq!(values[1], Vector4::new(1.0, 0.0, 0.0, 1.0));
        assert_eq!(values[2], Vector4::new(0.0, 1.0, 0.0, 1.0));
    }

    #[test]
    fn material_track_uses_param_name() {
        let group = GroupData {
            group_type: GroupType::Material,
            nodes: vec![NodeData {
                name: "hair".into(),
                tracks: vec![vector_track(
                    "CustomVector13",
                    vec![Vector4::new(1.0, 0.0, 0.0, 1.0)],
                )],
            }],
        };
        assert_eq!(group.nodes[0].tracks[0].name, "CustomVector13");
    }
}
