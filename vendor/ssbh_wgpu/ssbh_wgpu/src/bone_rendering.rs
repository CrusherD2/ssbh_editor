use crate::{
    animation::AnimationTransforms,
    shape::{sphere_indices, sphere_vertices, IndexedMeshBuffers},
    DeviceBufferExt,
};
use glam::Vec4Swizzles;
use ssbh_data::{hlpb_data::HlpbData, skel_data::SkelData};

// TODO: Create a shared outline renderer for outlining bones, joints, meshes, etc.
// It's too difficult to get a fixed outline width using two meshes and culling.
pub struct BonePipelines {
    pub bone_pipeline: wgpu::RenderPipeline,
    pub joint_pipeline: wgpu::RenderPipeline,
    pub bone_axes_pipeline: wgpu::RenderPipeline,
    pub bone_silhouette_pipeline: wgpu::RenderPipeline,
    pub joint_silhouette_pipeline: wgpu::RenderPipeline,
}

impl BonePipelines {
    pub fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> Self {
        // TODO: Move this to bone rendering?
        let bone_pipeline = skeleton_pipeline(
            device,
            "vs_bone",
            "fs_main",
            wgpu::Face::Back,
            surface_format,
        );
        let joint_pipeline = skeleton_line_pipeline(
            device,
            "vs_joint",
            "fs_stick",
            surface_format,
            Some(wgpu::DepthStencilState {
                format: crate::renderer::DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
        );
        let bone_axes_pipeline = bone_axes_pipeline(device, surface_format);

        let bone_silhouette_pipeline = skeleton_silhouette_pipeline(
            device,
            "vs_bone",
            "fs_silhouette",
            wgpu::Face::Back,
            surface_format,
        );
        let joint_silhouette_pipeline = skeleton_line_pipeline(
            device,
            "vs_joint",
            "fs_silhouette",
            surface_format,
            None,
        );

        Self {
            bone_pipeline,
            joint_pipeline,
            bone_axes_pipeline,
            bone_silhouette_pipeline,
            joint_silhouette_pipeline,
        }
    }
}

pub struct BoneBuffers {
    pub bone_buffers: IndexedMeshBuffers,
    pub joint_buffers: IndexedMeshBuffers,
    pub axes_buffers: IndexedMeshBuffers,
}

impl BoneBuffers {
    pub fn new(device: &wgpu::Device) -> Self {
        // TODO: Create these from shapes instead.
        let bone_buffers = IndexedMeshBuffers {
            vertex_buffer: bone_vertex_buffer(device),
            index_buffer: bone_index_buffer(device),
            index_count: bone_index_count() as u32,
        };

        let joint_buffers = IndexedMeshBuffers {
            vertex_buffer: joint_vertex_buffer(device),
            index_buffer: joint_index_buffer(device),
            index_count: joint_index_count() as u32,
        };

        let axes_buffers = IndexedMeshBuffers {
            vertex_buffer: axes_vertex_buffer(device),
            index_buffer: axes_index_buffer(device),
            index_count: bone_axes_index_count() as u32,
        };

        Self {
            bone_buffers,
            joint_buffers,
            axes_buffers,
        }
    }
}

pub fn joint_transforms(skel: &SkelData, anim_transforms: &AnimationTransforms) -> Vec<glam::Mat4> {
    // Stick length is taken from the rest pose, matching smash-ultimate-blender.
    // Each bone is drawn along its own Smash X axis instead of being forced to its parent.
    let lengths = rest_bone_lengths(skel);

    let mut joint_transforms: Vec<_> = skel
        .bones
        .iter()
        .enumerate()
        .map(|(i, _bone)| {
            let world = anim_transforms.world_transforms[i];
            let pos = world.col(3).xyz();
            // In Ultimate the bone X-axis points from parent to child.
            let axis = world.col(0).xyz();
            let dir = if axis.length_squared() > 1e-12 {
                axis.normalize()
            } else {
                glam::Vec3::X
            };

            let rotation = glam::Quat::from_rotation_arc(glam::Vec3::Y, dir);
            glam::Mat4::from_translation(pos)
                * glam::Mat4::from_quat(rotation)
                * glam::Mat4::from_scale(glam::vec3(1.0, lengths[i], 1.0))
        })
        .collect();
    joint_transforms.resize(crate::animation::MAX_BONE_COUNT, glam::Mat4::IDENTITY);
    joint_transforms
}

/// Bone display lengths used by smash-ultimate-blender (`fix_bone_length`).
/// Helper bones keep a default length so they are not stretched to unrelated children.
fn rest_bone_lengths(skel: &SkelData) -> Vec<f32> {
    const DEFAULT_LENGTH: f32 = 1.0;
    const MIN_LENGTH: f32 = 0.001;
    const HEAD_EPSILON: f32 = 0.00001;

    let n = skel.bones.len();
    let mut positions = vec![glam::Vec3::ZERO; n];
    for (i, bone) in skel.bones.iter().enumerate() {
        positions[i] = skel
            .calculate_world_transform(bone)
            .map(|t| glam::Mat4::from_cols_array_2d(&t).col(3).xyz())
            .unwrap_or(glam::Vec3::ZERO);
    }

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, bone) in skel.bones.iter().enumerate() {
        if let Some(parent) = bone.parent_index {
            if parent < n {
                children[parent].push(i);
            }
        }
    }

    let index_by_name = |name: &str| skel.bones.iter().position(|b| b.name == name);

    let mut lengths = vec![DEFAULT_LENGTH; n];
    for i in 0..n {
        let bone = &skel.bones[i];
        if bone.name.starts_with("H_") {
            continue;
        }

        let kids = &children[i];
        if kids.is_empty() {
            if let Some(parent) = bone.parent_index {
                if parent < n {
                    lengths[i] = lengths[parent];
                }
            }
            continue;
        }

        if kids.len() == 1 {
            let child = kids[0];
            if positions[i].abs_diff_eq(positions[child], HEAD_EPSILON) {
                continue;
            }
            lengths[i] = positions[i].distance(positions[child]);
            continue;
        }

        for &child in kids {
            if skel.bones[child].name == format!("{}_eff", bone.name) {
                lengths[i] = positions[i].distance(positions[child]);
            }
        }

        let set_length_to = |lengths: &mut [f32], target_name: &str| {
            if let Some(target) = index_by_name(target_name) {
                lengths[i] = positions[i].distance(positions[target]);
            }
        };

        match bone.name.as_str() {
            "FingerL10" | "FingerL20" | "FingerL30" | "FingerL40" | "FingerR10" | "FingerR20"
            | "FingerR30" | "FingerR40" => {
                let mut finger1 = bone.name.clone();
                finger1.pop();
                finger1.push('1');
                set_length_to(&mut lengths, &finger1);
            }
            "ArmL" | "ArmR" => {
                let side = bone.name.chars().last().unwrap_or('L');
                set_length_to(&mut lengths, &format!("Hand{side}"));
            }
            "ShoulderL" | "ShoulderR" => {
                let side = bone.name.chars().last().unwrap_or('L');
                set_length_to(&mut lengths, &format!("Arm{side}"));
            }
            "LegL" | "LegR" => {
                let side = bone.name.chars().last().unwrap_or('L');
                set_length_to(&mut lengths, &format!("Knee{side}"));
            }
            "KneeL" | "KneeR" => {
                let side = bone.name.chars().last().unwrap_or('L');
                set_length_to(&mut lengths, &format!("Foot{side}"));
            }
            "ClavicleC" => set_length_to(&mut lengths, "Neck"),
            _ => {}
        }
    }

    for length in &mut lengths {
        if *length < MIN_LENGTH {
            *length = MIN_LENGTH;
        }
    }

    lengths
}

pub fn bone_axes_index_count() -> usize {
    bone_axes_indices().len()
}

pub fn bone_index_count() -> usize {
    sphere_indices(8, 8, crate::shape::SphereRange::Full).len()
}

pub fn joint_index_count() -> usize {
    stick_indices().len()
}

pub fn bone_colors_buffer(
    device: &wgpu::Device,
    skel: Option<&SkelData>,
    hlpb: Option<&HlpbData>,
) -> wgpu::Buffer {
    device.create_buffer_from_data(
        "Bone Colors Buffer",
        &bone_colors(skel, hlpb),
        wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    )
}

pub fn bone_vertex_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer_from_data(
        "Bone Vertex Buffer",
        &sphere_vertices(8, 8, crate::shape::SphereRange::Full),
        wgpu::BufferUsages::VERTEX,
    )
}

pub fn bone_index_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_index_buffer(
        "Bone Index Buffer",
        &sphere_indices(8, 8, crate::shape::SphereRange::Full),
    )
}

pub fn joint_vertex_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer_from_data(
        "Bone Joint Vertex Buffer",
        &stick_vertices(),
        wgpu::BufferUsages::VERTEX,
    )
}

pub fn joint_index_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_index_buffer("Joint Index Buffer", &stick_indices())
}

pub fn axes_vertex_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer_from_data(
        "Bone Axes Vertex Buffer",
        &[
            // Use the normals to store colors.
            // X+
            [0f32, 0f32, 0f32, 1.0],
            [1f32, 0f32, 0f32, 1.0],
            [1f32, 0f32, 0f32, 1.0],
            [1f32, 0f32, 0f32, 1.0],
            // Y+
            [0f32, 0f32, 0f32, 1.0],
            [0f32, 1f32, 0f32, 1.0],
            [0f32, 1f32, 0f32, 1.0],
            [0f32, 1f32, 0f32, 1.0],
            // Z+
            [0f32, 0f32, 0f32, 1.0],
            [0f32, 0f32, 1f32, 1.0],
            [0f32, 0f32, 1f32, 1.0],
            [0f32, 0f32, 1f32, 1.0],
        ],
        wgpu::BufferUsages::VERTEX,
    )
}

pub fn axes_index_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_index_buffer("Bone Axes Index Buffer", &bone_axes_indices())
}

fn bone_axes_indices() -> Vec<u32> {
    vec![0, 1, 2, 3, 4, 5]
}

fn stick_vertices() -> Vec<[f32; 4]> {
    // Unit line along +Y. Pos0 Nrm0 Pos1 Nrm1.
    vec![
        [0.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
    ]
}

fn stick_indices() -> Vec<u32> {
    vec![0, 1]
}

fn bone_colors(skel: Option<&SkelData>, hlpb: Option<&HlpbData>) -> Vec<[f32; 4]> {
    // Match smash-ultimate-blender: H_ helpers are purple (THEME06), S_ swing bones are blue (THEME04).
    let helper_color = [0.55, 0.22, 0.82, 1.0];
    let swing_color = [0.20, 0.50, 0.95, 1.0];
    let default_color = [0.85, 0.85, 0.85, 1.0];

    let mut colors = vec![[0.0; 4]; crate::animation::MAX_BONE_COUNT];
    if let Some(skel) = skel {
        for (i, bone) in skel.bones.iter().enumerate() {
            colors[i] = if bone.name.starts_with("H_") {
                helper_color
            } else if bone.name.starts_with("S_") {
                swing_color
            } else {
                default_color
            };

            // Helper constraints can target bones that don't use the H_ prefix.
            if !bone.name.starts_with("H_") && !bone.name.starts_with("S_") {
                if let Some(hlpb) = hlpb {
                    for constraint in &hlpb.aim_constraints {
                        if bone.name == constraint.target_bone_name2 {
                            colors[i] = helper_color;
                        }
                    }

                    for constraint in &hlpb.orient_constraints {
                        if bone.name == constraint.target_bone_name {
                            colors[i] = helper_color;
                        }
                    }
                }
            }
        }
    }
    colors
}

// TODO: Create a separate pipeline for the outline that sets stencil.
fn skeleton_pipeline(
    device: &wgpu::Device,
    vertex_entry: &str,
    fragment_entry: &str,
    cull_face: wgpu::Face,
    surface_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = crate::shader::skeleton::create_shader_module(device);
    let layout = crate::shader::skeleton::create_pipeline_layout(device);

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Skeleton Pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(vertex_entry),
            buffers: &[crate::shader::skeleton::VertexInput::vertex_buffer_layout(
                wgpu::VertexStepMode::Vertex,
            )],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(fragment_entry),
            targets: &[Some(surface_format.into())],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(cull_face),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: crate::renderer::DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn skeleton_line_pipeline(
    device: &wgpu::Device,
    vertex_entry: &str,
    fragment_entry: &str,
    surface_format: wgpu::TextureFormat,
    depth_stencil: Option<wgpu::DepthStencilState>,
) -> wgpu::RenderPipeline {
    let module = crate::shader::skeleton::create_shader_module(device);
    let layout = crate::shader::skeleton::create_pipeline_layout(device);

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Skeleton Stick Pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(vertex_entry),
            buffers: &[crate::shader::skeleton::VertexInput::vertex_buffer_layout(
                wgpu::VertexStepMode::Vertex,
            )],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(fragment_entry),
            targets: &[Some(surface_format.into())],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::LineList,
            ..Default::default()
        },
        depth_stencil,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn skeleton_silhouette_pipeline(
    device: &wgpu::Device,
    vertex_entry: &str,
    fragment_entry: &str,
    cull_face: wgpu::Face,
    surface_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = crate::shader::skeleton::create_shader_module(device);
    let layout = crate::shader::skeleton::create_pipeline_layout(device);

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Skeleton Silhouette Pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(vertex_entry),
            buffers: &[crate::shader::skeleton::VertexInput::vertex_buffer_layout(
                wgpu::VertexStepMode::Vertex,
            )],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(fragment_entry),
            targets: &[Some(surface_format.into())],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(cull_face),
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn bone_axes_pipeline(
    device: &wgpu::Device,
    surface_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = crate::shader::skeleton::create_shader_module(device);
    let layout = crate::shader::skeleton::create_pipeline_layout(device);
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Bone Axes Pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_axes"),
            buffers: &[crate::shader::skeleton::VertexInput::vertex_buffer_layout(
                wgpu::VertexStepMode::Vertex,
            )],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(crate::shader::skeleton::fragment_state(
            &shader,
            &crate::shader::skeleton::fs_axes_entry([Some(surface_format.into())]),
        )),
        primitive: wgpu::PrimitiveState {
            polygon_mode: wgpu::PolygonMode::Line,
            topology: wgpu::PrimitiveTopology::LineList,
            ..Default::default()
        },
        // TODO: Just disable the depth?
        depth_stencil: Some(wgpu::DepthStencilState {
            format: crate::renderer::DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}
