use super::{
    nud::{self, NudMaterial, NudMesh, NudModel, NudPolygon, NudVertex},
    nut, omo, vbn,
    vbn::VbnSkeleton,
};
use anyhow::Result;
use glam::{Mat4, Vec3};
use log::{info, warn};
use nutexb::NutexbFile;
use ssbh_data::{
    Vector3, Vector4,
    anim_data::{
        AnimData, GroupData, GroupType, NodeData, TrackData, TrackValues, Transform, TransformFlags,
    },
    matl_data::{
        BlendStateParam, BooleanParam, CullMode, FloatParam, MatlData, MatlEntryData, ParamId,
        RasterizerStateData, RasterizerStateParam, SamplerParam, TextureParam, Vector4Param,
        WrapMode,
    },
    mesh_data::{AttributeData, BoneInfluence, MeshData, MeshObjectData, VectorData, VertexWeight},
    modl_data::{ModlData, ModlEntryData},
    skel_data::{BillboardType, BoneData, SkelData},
};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::material::{default_material, default_sampler};

pub struct ConvertedPokken {
    pub mesh: Option<(String, MeshData)>,
    pub skel: Option<(String, SkelData)>,
    pub matl: Option<(String, MatlData)>,
    pub modl: Option<(String, ModlData)>,
    pub nutexbs: Vec<(String, NutexbFile)>,
    pub anims: Vec<(String, AnimData)>,
}

pub fn convert_folder(folder: &Path) -> Result<ConvertedPokken> {
    let files = list_files(folder)?;
    let nud_path = first_with_ext(&files, "nud");
    let vbn_path = first_with_ext(&files, "vbn").or_else(|| find_nearby_vbn(folder));
    let nut_paths: Vec<_> = files
        .iter()
        .filter(|p| extension_eq(p, "nut"))
        .cloned()
        .collect();
    let omo_paths: Vec<_> = files
        .iter()
        .filter(|p| extension_eq(p, "omo"))
        .cloned()
        .collect();

    let skeleton = vbn_path
        .as_ref()
        .and_then(|path| match vbn::parse_vbn_file(path) {
            Ok(skel) => {
                info!("Loaded Pokken skeleton from {}", path.display());
                Some(skel)
            }
            Err(e) => {
                warn!("Failed to parse VBN {}: {e}", path.display());
                None
            }
        });

    let mut converted = ConvertedPokken {
        mesh: None,
        skel: match (skeleton.as_ref(), vbn_path.as_ref()) {
            (Some(skel), Some(path)) => Some((file_name(path), skel_from_vbn(skel))),
            _ => None,
        },
        matl: None,
        modl: None,
        nutexbs: Vec::new(),
        anims: Vec::new(),
    };

    for path in &nut_paths {
        match nut::parse_nut_file(path) {
            Ok(textures) => {
                info!(
                    "Loaded {} Pokken texture(s) from {}",
                    textures.len(),
                    path.display()
                );
                for texture in textures {
                    match nut::nut_to_nutexb(&texture) {
                        Ok(nutexb) => {
                            converted
                                .nutexbs
                                .push((format!("{:08X}", texture.texture_id), nutexb));
                        }
                        Err(e) => warn!(
                            "Failed to convert NUT texture 0x{:08X}: {e}",
                            texture.texture_id
                        ),
                    }
                }
            }
            Err(e) => warn!("Failed to parse NUT {}: {e}", path.display()),
        }
    }

    if let Some(path) = nud_path {
        match nud::parse_nud_file(&path) {
            Ok(model) => {
                info!(
                    "Loaded Pokken model {} with {} mesh(es)",
                    path.display(),
                    model.meshes.len()
                );
                let nud_name = file_name(&path);
                let skel_name = vbn_path
                    .as_ref()
                    .map(|p| file_name(p))
                    .unwrap_or_else(|| nud_name.clone());
                let (mesh, matl, modl) =
                    mesh_from_nud(&model, skeleton.as_ref(), &nud_name, &skel_name);
                converted.mesh = Some((nud_name.clone(), mesh));
                converted.matl = Some((nud_name.clone(), matl));
                converted.modl = Some((nud_name, modl));
            }
            Err(e) => warn!("Failed to parse NUD {}: {e}", path.display()),
        }
    }

    for path in &omo_paths {
        match omo::parse_omo_file(path) {
            Ok(animation) => {
                converted.anims.push((
                    file_name(path),
                    anim_from_omo(&animation, skeleton.as_ref()),
                ));
            }
            Err(e) => warn!("Failed to parse OMO {}: {e}", path.display()),
        }
    }

    Ok(converted)
}

fn list_files(folder: &Path) -> Result<Vec<PathBuf>> {
    Ok(std::fs::read_dir(folder)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .collect())
}

fn first_with_ext(files: &[PathBuf], ext: &str) -> Option<PathBuf> {
    files.iter().find(|p| extension_eq(p, ext)).cloned()
}

fn extension_eq(path: &Path, ext: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn find_nearby_vbn(folder: &Path) -> Option<PathBuf> {
    let parent = folder.parent()?;
    let mut candidates = Vec::new();
    if let Ok(entries) = std::fs::read_dir(parent) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && extension_eq(&path, "vbn") {
                return Some(path);
            }
            if path.is_dir() && path != folder {
                candidates.push(path);
            }
        }
    }
    for dir in candidates {
        if let Ok(files) = list_files(&dir) {
            if let Some(vbn) = first_with_ext(&files, "vbn") {
                return Some(vbn);
            }
        }
    }
    None
}

fn skel_from_vbn(skeleton: &VbnSkeleton) -> SkelData {
    let bone_count = skeleton.bones.len();
    if let Some(root) = skeleton.bones.first() {
        info!(
            "VBN rest '{}': {} bones, pos={:?} euler={:?} scale={:?}",
            root.name, bone_count, root.position, root.rotation, root.scale
        );
    }
    SkelData {
        major_version: 1,
        minor_version: 0,
        bones: skeleton
            .bones
            .iter()
            .enumerate()
            .map(|(index, bone)| BoneData {
                name: bone.name.clone(),
                transform: vbn_local_matrix(bone.position, bone.rotation, bone.scale)
                    .to_cols_array_2d(),
                parent_index: valid_parent_index(bone.parent_index, index, bone_count),
                billboard_type: BillboardType::Disabled,
            })
            .collect(),
    }
}

fn valid_parent_index(parent_index: i32, bone_index: usize, bone_count: usize) -> Option<usize> {
    if parent_index < 0 {
        return None;
    }
    let parent = parent_index as usize;
    if parent < bone_count && parent != bone_index {
        Some(parent)
    } else {
        None
    }
}

/// Smash Forge / Blender VBN rest pose, column-vector form:
/// `T * Rz * Ry * Rx * S` with XYZ Euler in radians.
fn vbn_local_matrix(position: [f32; 3], rotation: [f32; 3], scale: [f32; 3]) -> Mat4 {
    let translation = Mat4::from_translation(Vec3::from(position));
    let rotation = Mat4::from_rotation_z(rotation[2])
        * Mat4::from_rotation_y(rotation[1])
        * Mat4::from_rotation_x(rotation[0]);
    let scale = Mat4::from_scale(Vec3::from(scale));
    translation * rotation * scale
}

fn mesh_from_nud(
    model: &NudModel,
    skeleton: Option<&VbnSkeleton>,
    nud_name: &str,
    skel_name: &str,
) -> (MeshData, MatlData, ModlData) {
    let mut objects = Vec::new();
    let mut materials = Vec::new();
    let mut modl_entries = Vec::new();
    let mut subindices: HashMap<String, u64> = HashMap::new();

    for mesh in &model.meshes {
        for polygon in mesh
            .polygons
            .iter()
            .filter(|p| !p.vertices.is_empty() && !p.vertex_indices.is_empty())
        {
            let name = if mesh.name.trim().is_empty() {
                "PokkenMesh".to_owned()
            } else {
                mesh.name.clone()
            };
            let subindex = *subindices.entry(name.clone()).or_insert(0);
            *subindices.get_mut(&name).unwrap() += 1;

            let material_label = format!("{name}{subindex}");
            let object = mesh_object_from_polygon(mesh, polygon, skeleton, name.clone(), subindex);
            materials.push(matl_from_polygon(polygon, &material_label));
            modl_entries.push(ModlEntryData {
                mesh_object_name: name,
                mesh_object_subindex: subindex,
                material_label,
            });
            objects.push(object);
        }
    }

    let mesh = MeshData {
        major_version: 1,
        minor_version: 10,
        objects,
    };
    let matl = MatlData {
        major_version: 1,
        minor_version: 6,
        entries: materials,
    };
    let modl = ModlData {
        major_version: 1,
        minor_version: 7,
        model_name: Path::new(nud_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("pokken_model")
            .to_owned(),
        skeleton_file_name: skel_name.to_owned(),
        material_file_names: vec![nud_name.to_owned()],
        animation_file_name: None,
        mesh_file_name: nud_name.to_owned(),
        entries: modl_entries,
    };
    (mesh, matl, modl)
}

fn mesh_object_from_polygon(
    mesh: &NudMesh,
    polygon: &NudPolygon,
    skeleton: Option<&VbnSkeleton>,
    name: String,
    subindex: u64,
) -> MeshObjectData {
    let triangles = nud::convert_to_triangles(&polygon.vertex_indices, polygon.strip);
    let parent_bone_name = if polygon.bone_type() == 0 {
        skeleton
            .and_then(|skel| skel.bone_name(i32::from(mesh.single_bind_bone)))
            .unwrap_or("")
            .to_owned()
    } else {
        String::new()
    };

    let positions: Vec<[f32; 3]> = polygon.vertices.iter().map(|v| v.position).collect();
    let normals: Vec<[f32; 3]> = polygon
        .vertices
        .iter()
        .map(|v| v.normal.unwrap_or([0.0, 1.0, 0.0]))
        .collect();
    let uvs = transformed_uvs(&polygon.vertices, polygon.materials.first());
    let colors: Vec<[f32; 4]> = polygon
        .vertices
        .iter()
        .map(|v| v.color.unwrap_or([1.0, 1.0, 1.0, 1.0]))
        .collect();
    let tangents: Vec<[f32; 4]> = polygon
        .vertices
        .iter()
        .map(|v| match v.tangent {
            Some(t) => [t[0], t[1], t[2], 1.0],
            None => [1.0, 0.0, 0.0, 1.0],
        })
        .collect();

    MeshObjectData {
        name,
        subindex,
        parent_bone_name,
        sort_bias: mesh.sort_bias as i32,
        disable_depth_write: false,
        disable_depth_test: false,
        vertex_indices: triangles,
        positions: vec![AttributeData {
            name: "Position0".to_owned(),
            data: VectorData::Vector3(positions),
        }],
        normals: vec![AttributeData {
            name: "Normal0".to_owned(),
            data: VectorData::Vector3(normals),
        }],
        binormals: Vec::new(),
        tangents: vec![AttributeData {
            name: "Tangent0".to_owned(),
            data: VectorData::Vector4(tangents),
        }],
        texture_coordinates: vec![AttributeData {
            name: "map1".to_owned(),
            data: VectorData::Vector2(uvs),
        }],
        color_sets: vec![AttributeData {
            name: "colorSet1".to_owned(),
            data: VectorData::Vector4(colors),
        }],
        bone_influences: bone_influences(&polygon.vertices, skeleton),
    }
}

fn transformed_uvs(vertices: &[NudVertex], material: Option<&NudMaterial>) -> Vec<[f32; 2]> {
    let sampler = material.and_then(|m| {
        m.properties
            .get("NU_colorSamplerUV")
            .or_else(|| m.properties.get("colorSamplerUV"))
            .copied()
    });
    vertices
        .iter()
        .map(|v| {
            let mut uv = v.uv_coordinates.first().copied().unwrap_or([0.0, 0.0]);
            if let Some(sampler) = sampler {
                uv[0] = sampler[0] * (uv[0] + sampler[2]);
                uv[1] = sampler[1] * (uv[1] + sampler[3]);
            }
            uv
        })
        .collect()
}

fn bone_influences(vertices: &[NudVertex], skeleton: Option<&VbnSkeleton>) -> Vec<BoneInfluence> {
    let Some(skeleton) = skeleton else {
        return Vec::new();
    };
    let mut weights: BTreeMap<String, Vec<VertexWeight>> = BTreeMap::new();
    let mut missing = 0u32;
    for (vertex_index, vertex) in vertices.iter().enumerate() {
        for (bone_id, weight) in vertex.bone_ids.iter().zip(vertex.bone_weights.iter()) {
            if *weight <= 0.0 {
                continue;
            }
            let Some(name) = skeleton.bone_name(*bone_id) else {
                missing += 1;
                continue;
            };
            weights
                .entry(name.to_owned())
                .or_default()
                .push(VertexWeight {
                    vertex_index: vertex_index as u32,
                    vertex_weight: *weight,
                });
        }
    }
    if missing > 0 {
        warn!(
            "NUD referenced {missing} weighted bone index(es) outside 0..{}",
            skeleton.bones.len()
        );
    }
    weights
        .into_iter()
        .map(|(bone_name, vertex_weights)| BoneInfluence {
            bone_name,
            vertex_weights,
        })
        .collect()
}

fn matl_from_polygon(polygon: &NudPolygon, label: &str) -> MatlEntryData {
    let mut entry = default_material();
    entry.material_label = label.to_owned();
    entry.shader_label = "SFX_PBS_0100000008008269_opaque".to_owned();

    if let Some(material) = polygon.materials.first() {
        if let Some(texture) = material.textures.first() {
            let tex_name = format!("{:08X}", texture.hash);
            if let Some(param) = entry
                .textures
                .iter_mut()
                .find(|t| t.param_id == ParamId::Texture0)
            {
                param.data = tex_name;
            } else {
                entry
                    .textures
                    .push(TextureParam::new(ParamId::Texture0, tex_name));
            }
            let wrap_s = wrap_mode(texture.wrap_mode_s);
            let wrap_t = wrap_mode(texture.wrap_mode_t);
            if let Some(sampler) = entry
                .samplers
                .iter_mut()
                .find(|s| s.param_id == ParamId::Sampler0)
            {
                sampler.data.wraps = wrap_s;
                sampler.data.wrapt = wrap_t;
            } else {
                let mut sampler = default_sampler();
                sampler.wraps = wrap_s;
                sampler.wrapt = wrap_t;
                entry
                    .samplers
                    .push(SamplerParam::new(ParamId::Sampler0, sampler));
            }
        }

        if let Some(rasterizer) = entry
            .rasterizer_states
            .iter_mut()
            .find(|r| r.param_id == ParamId::RasterizerState0)
        {
            rasterizer.data.cull_mode = match material.cull_mode {
                0 => CullMode::Disabled,
                0x0405 => CullMode::Front,
                _ => CullMode::Back,
            };
        } else {
            entry.rasterizer_states.push(RasterizerStateParam::new(
                ParamId::RasterizerState0,
                RasterizerStateData {
                    cull_mode: CullMode::Back,
                    ..Default::default()
                },
            ));
        }
    }

    if entry
        .blend_states
        .iter()
        .all(|b| b.param_id != ParamId::BlendState0)
    {
        entry.blend_states.push(BlendStateParam::new(
            ParamId::BlendState0,
            Default::default(),
        ));
    }
    if entry
        .floats
        .iter()
        .all(|f| f.param_id != ParamId::CustomFloat8)
    {
        entry
            .floats
            .push(FloatParam::new(ParamId::CustomFloat8, 0.4));
    }
    if entry
        .booleans
        .iter()
        .all(|b| b.param_id != ParamId::CustomBoolean1)
    {
        entry
            .booleans
            .push(BooleanParam::new(ParamId::CustomBoolean1, true));
    }
    if entry
        .vectors
        .iter()
        .all(|v| v.param_id != ParamId::CustomVector8)
    {
        entry.vectors.push(Vector4Param::new(
            ParamId::CustomVector8,
            Vector4::new(1.0, 1.0, 1.0, 1.0),
        ));
    }
    entry
}

fn wrap_mode(mode: u8) -> WrapMode {
    match mode {
        0 => WrapMode::ClampToEdge,
        2 => WrapMode::MirroredRepeat,
        _ => WrapMode::Repeat,
    }
}

fn anim_from_omo(animation: &omo::OmoAnimation, skeleton: Option<&VbnSkeleton>) -> AnimData {
    let frame_count = animation.frame_count.max(1) as usize;
    let rest: HashMap<u32, Transform> = skeleton
        .map(|skel| {
            skel.bones
                .iter()
                .map(|bone| {
                    (
                        bone.bone_id,
                        rest_transform(bone.position, bone.rotation, bone.scale),
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    let mut matched = 0;
    let nodes = animation
        .bone_tracks
        .iter()
        .filter_map(|track| {
            let name = skeleton.and_then(|skel| skel.name_for_hash(track.bone_hash))?;
            matched += 1;
            let rest_transform = rest
                .get(&track.bone_hash)
                .copied()
                .unwrap_or(Transform::IDENTITY);
            let has_translation = track.frames.iter().any(|f| f.location.is_some());
            let has_rotation = track.frames.iter().any(|f| f.rotation.is_some());
            let has_scale = track.frames.iter().any(|f| f.scale.is_some());
            if !has_translation && !has_rotation && !has_scale {
                return None;
            }

            let values: Vec<Transform> = (0..frame_count)
                .map(|frame| {
                    let sample = track.frames.get(frame);
                    let translation = sample.and_then(|s| s.location).unwrap_or([
                        rest_transform.translation.x,
                        rest_transform.translation.y,
                        rest_transform.translation.z,
                    ]);
                    let rotation = sample
                        .and_then(|s| s.rotation)
                        .map(stabilize_quat)
                        .unwrap_or([
                            rest_transform.rotation.x,
                            rest_transform.rotation.y,
                            rest_transform.rotation.z,
                            rest_transform.rotation.w,
                        ]);
                    let scale = sample.and_then(|s| s.scale).unwrap_or([
                        rest_transform.scale.x,
                        rest_transform.scale.y,
                        rest_transform.scale.z,
                    ]);
                    Transform {
                        scale: Vector3::new(scale[0], scale[1], scale[2]),
                        rotation: Vector4::new(rotation[0], rotation[1], rotation[2], rotation[3]),
                        translation: Vector3::new(translation[0], translation[1], translation[2]),
                    }
                })
                .collect();
            Some(NodeData {
                name: name.to_owned(),
                tracks: vec![TrackData {
                    name: "Transform".to_owned(),
                    compensate_scale: false,
                    transform_flags: TransformFlags {
                        override_translation: !has_translation,
                        override_rotation: !has_rotation,
                        override_scale: !has_scale,
                        override_compensate_scale: false,
                    },
                    values: TrackValues::Transform(values),
                }],
            })
        })
        .collect();

    if let Some(skel) = skeleton {
        info!(
            "OMO '{}': matched {matched} of {} tracks to {} skeleton bones",
            animation.name,
            animation.bone_tracks.len(),
            skel.bones.len()
        );
    } else {
        warn!(
            "OMO '{}': no VBN skeleton found, animation will not bind to bones",
            animation.name
        );
    }

    AnimData {
        major_version: 2,
        minor_version: 0,
        final_frame_index: (frame_count.saturating_sub(1)) as f32,
        groups: vec![GroupData {
            group_type: GroupType::Transform,
            nodes,
        }],
    }
}

fn rest_transform(position: [f32; 3], rotation: [f32; 3], scale: [f32; 3]) -> Transform {
    let (scale, rotation, translation) =
        vbn_local_matrix(position, rotation, scale).to_scale_rotation_translation();
    let rotation = stabilize_quat(rotation.to_array());
    Transform {
        scale: Vector3::new(scale.x, scale.y, scale.z),
        rotation: Vector4::new(rotation[0], rotation[1], rotation[2], rotation[3]),
        translation: Vector3::new(translation.x, translation.y, translation.z),
    }
}

fn stabilize_quat(q: [f32; 4]) -> [f32; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let q = if len < 1e-8 {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    };
    if q[3] < 0.0 {
        [-q[0], -q[1], -q[2], -q[3]]
    } else {
        q
    }
}
