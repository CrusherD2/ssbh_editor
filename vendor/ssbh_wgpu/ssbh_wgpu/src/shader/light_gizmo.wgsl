struct VertexInput {
    @location(0) position: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
};

struct CameraTransforms {
    model_view_matrix: mat4x4<f32>,
    projection_matrix: mat4x4<f32>,
    mvp_matrix: mat4x4<f32>,
    mvp_inv_matrix: mat4x4<f32>,
    camera_pos: vec4<f32>,
    screen_dimensions: vec4<f32>,
};

struct PerGizmo {
    world_transform: mat4x4<f32>,
    color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraTransforms;

@group(1) @binding(0)
var<uniform> per_gizmo: PerGizmo;

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let world_position = per_gizmo.world_transform * vec4(in.position.xyz, 1.0);
    out.clip_position = camera.mvp_matrix * world_position;
    return out;
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return vec4(pow(per_gizmo.color.xyz, vec3(2.2)), 1.0);
}
