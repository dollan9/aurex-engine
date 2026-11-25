struct ShadowPassUniform {
    light_view_proj: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> shadow_pass: ShadowPassUniform;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct InstanceIn {
    @location(3) model_c0: vec4<f32>,
    @location(4) model_c1: vec4<f32>,
    @location(5) model_c2: vec4<f32>,
    @location(6) model_c3: vec4<f32>,
    @location(7) albedo: vec4<f32>,
    @location(8) pbr_params: vec4<f32>,
    @location(9) normal_c0: vec3<f32>,
    @location(10) normal_c1: vec3<f32>,
    @location(11) normal_c2: vec3<f32>,
};

@vertex
fn vs_shadow(in: VertexIn, inst: InstanceIn) -> @builtin(position) vec4<f32> {
    let model = mat4x4<f32>(inst.model_c0, inst.model_c1, inst.model_c2, inst.model_c3);
    let world_p = model * vec4<f32>(in.position, 1.0);
    return shadow_pass.light_view_proj * world_p;
}
