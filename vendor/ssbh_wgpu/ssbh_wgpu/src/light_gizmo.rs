use crate::{
    animation::lighting::{
        lighting_gizmos, training_lighting_gizmos, LightGizmo, MAX_LIGHT_GIZMOS,
    },
    shape::IndexedMeshBuffers,
    DeviceBufferExt, QueueExt,
};
use ssbh_data::anim_data::AnimData;
use std::f32::consts::TAU;

const ARROW_LENGTH: f32 = 12.0;
const ARROW_COLOR: glam::Vec4 = glam::vec4(0.72, 0.72, 0.72, 1.0);

struct GizmoSlot {
    buffer: wgpu::Buffer,
    bind_group: crate::shader::light_gizmo::bind_groups::BindGroup1,
}

/// Draws directional arrows for stage lighting vectors.
pub struct LightGizmoRenderer {
    pipeline: wgpu::RenderPipeline,
    camera_bind_group: crate::shader::light_gizmo::bind_groups::BindGroup0,
    arrow_buffers: IndexedMeshBuffers,
    slots: Vec<GizmoSlot>,
    gizmos: Vec<LightGizmo>,
}

impl LightGizmoRenderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        camera_buffer: &wgpu::Buffer,
        color_format: wgpu::TextureFormat,
    ) -> Self {
        let pipeline = light_gizmo_pipeline(device, color_format);
        let camera_bind_group = crate::shader::light_gizmo::bind_groups::BindGroup0::from_bindings(
            device,
            crate::shader::light_gizmo::bind_groups::BindGroupLayout0 {
                camera: camera_buffer.as_entire_buffer_binding(),
            },
        );

        let (vertices, indices) = arrow_mesh();
        let arrow_buffers = IndexedMeshBuffers::from_vertices(device, &vertices, &indices);

        let identity = crate::shader::light_gizmo::PerGizmo {
            world_transform: glam::Mat4::IDENTITY,
            color: ARROW_COLOR,
        };

        let slots = (0..MAX_LIGHT_GIZMOS)
            .map(|_| {
                let buffer = device.create_buffer_from_data(
                    "Light Gizmo Buffer",
                    &[identity],
                    wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                );
                let bind_group =
                    crate::shader::light_gizmo::bind_groups::BindGroup1::from_bindings(
                        device,
                        crate::shader::light_gizmo::bind_groups::BindGroupLayout1 {
                            per_gizmo: buffer.as_entire_buffer_binding(),
                        },
                    );
                GizmoSlot { buffer, bind_group }
            })
            .collect();

        let mut renderer = Self {
            pipeline,
            camera_bind_group,
            arrow_buffers,
            slots,
            gizmos: Vec::new(),
        };
        renderer.reset_to_training(queue);
        renderer
    }

    pub fn gizmos(&self) -> &[LightGizmo] {
        &self.gizmos
    }

    pub fn update_from_anim(&mut self, queue: &wgpu::Queue, data: &AnimData, frame: f32) {
        self.set_gizmos(queue, lighting_gizmos(data, frame));
    }

    pub fn reset_to_training(&mut self, queue: &wgpu::Queue) {
        self.set_gizmos(queue, training_lighting_gizmos());
    }

    fn set_gizmos(&mut self, queue: &wgpu::Queue, gizmos: Vec<LightGizmo>) {
        self.gizmos = gizmos;
        for (gizmo, slot) in self.gizmos.iter().zip(self.slots.iter()) {
            let dir = if gizmo.direction.length_squared() > 1e-10 {
                gizmo.direction.normalize()
            } else {
                glam::Vec3::NEG_Y
            };
            let rotation = glam::Quat::from_rotation_arc(glam::Vec3::Z, dir);
            let per_gizmo = crate::shader::light_gizmo::PerGizmo {
                world_transform: glam::Mat4::from_translation(gizmo.position)
                    * glam::Mat4::from_quat(rotation)
                    * glam::Mat4::from_scale(glam::Vec3::splat(ARROW_LENGTH)),
                color: ARROW_COLOR,
            };
            queue.write_data(&slot.buffer, &[per_gizmo]);
        }
    }

    pub fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        if self.gizmos.is_empty() {
            return;
        }

        pass.set_pipeline(&self.pipeline);
        self.arrow_buffers.set(pass);

        for (_gizmo, slot) in self.gizmos.iter().zip(self.slots.iter()) {
            crate::shader::light_gizmo::set_bind_groups(
                pass,
                &self.camera_bind_group,
                &slot.bind_group,
            );
            pass.draw_indexed(0..self.arrow_buffers.index_count, 0, 0..1);
        }
    }
}

fn light_gizmo_pipeline(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = crate::shader::light_gizmo::create_shader_module(device);
    let layout = crate::shader::light_gizmo::create_pipeline_layout(device);

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Light Gizmo Pipeline"),
        layout: Some(&layout),
        vertex: crate::shader::light_gizmo::vertex_state(
            &shader,
            &crate::shader::light_gizmo::vs_main_entry(wgpu::VertexStepMode::Vertex),
        ),
        fragment: Some(crate::shader::light_gizmo::fragment_state(
            &shader,
            &crate::shader::light_gizmo::fs_main_entry([Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })]),
        )),
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn arrow_mesh() -> (Vec<[f32; 4]>, Vec<u32>) {
    // Unit arrow along +Z: cylinder shaft then cone head.
    let sectors = 12u32;
    let shaft_radius = 0.012;
    let head_radius = 0.04;
    let shaft_end = 0.72;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let ring = |z: f32, radius: f32, verts: &mut Vec<[f32; 4]>| {
        let start = verts.len() as u32;
        for i in 0..sectors {
            let angle = i as f32 * TAU / sectors as f32;
            verts.push([angle.cos() * radius, angle.sin() * radius, z, 1.0]);
        }
        start
    };

    let shaft_base = ring(0.0, shaft_radius, &mut vertices);
    let shaft_top = ring(shaft_end, shaft_radius, &mut vertices);
    let head_base = ring(shaft_end, head_radius, &mut vertices);
    let tip = vertices.len() as u32;
    vertices.push([0.0, 0.0, 1.0, 1.0]);
    let origin = vertices.len() as u32;
    vertices.push([0.0, 0.0, 0.0, 1.0]);

    for i in 0..sectors {
        let next = (i + 1) % sectors;
        // Shaft sides.
        indices.extend_from_slice(&[
            shaft_base + i,
            shaft_base + next,
            shaft_top + i,
            shaft_top + i,
            shaft_base + next,
            shaft_top + next,
        ]);
        // Shaft cap at the tail.
        indices.extend_from_slice(&[origin, shaft_base + next, shaft_base + i]);
        // Cone sides.
        indices.extend_from_slice(&[head_base + i, head_base + next, tip]);
        // Cone underside.
        indices.extend_from_slice(&[head_base + i, shaft_top + i, head_base + next]);
        indices.extend_from_slice(&[head_base + next, shaft_top + i, shaft_top + next]);
    }

    (vertices, indices)
}
