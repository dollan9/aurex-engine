struct LineCameraUniform {
    view_proj: mat4x4<f32>,
    color_params: vec4<f32>, // x = output_srgb_flag (1.0 for linear Unorm target, 0.0 for hardware sRGB target)
};

@group(0) @binding(0)
var<uniform> cam: LineCameraUniform;

struct LineVertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct LineVertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) linear_color: vec4<f32>,
};

fn srgb_to_linear(srgb: vec3<f32>) -> vec3<f32> {
    let c = max(srgb, vec3<f32>(0.0));
    let lo = c / 12.92;
    let safe_c = max(c, vec3<f32>(0.04045));
    let hi = pow((safe_c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(lo, hi, c > vec3<f32>(0.04045));
}

fn linear_to_srgb(linear: vec3<f32>) -> vec3<f32> {
    let c = clamp(linear, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = c * 12.92;
    let safe_c = max(c, vec3<f32>(0.0031308));
    let hi = 1.055 * pow(safe_c, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(lo, hi, c > vec3<f32>(0.0031308));
}

@vertex
fn vs_main(in: LineVertexIn) -> LineVertexOut {
    var out: LineVertexOut;
    out.clip_pos = cam.view_proj * vec4<f32>(in.position, 1.0);
    // Decode authored sRGB vertex color to linear so segment gradients interpolate in linear space.
    out.linear_color = vec4<f32>(srgb_to_linear(in.color.rgb), clamp(in.color.a, 0.0, 1.0));
    return out;
}

@fragment
fn fs_main(in: LineVertexOut) -> @location(0) vec4<f32> {
    let out_rgb = select(
        clamp(in.linear_color.rgb, vec3<f32>(0.0), vec3<f32>(1.0)),
        linear_to_srgb(in.linear_color.rgb),
        cam.color_params.x > 0.5
    );
    return vec4<f32>(out_rgb, in.linear_color.a);
}
