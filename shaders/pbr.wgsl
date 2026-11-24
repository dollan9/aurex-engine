struct CameraUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    ambient_sky: vec4<f32>,
    ambient_ground: vec4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>, // x = density, y = start, z = unlit_flag, w = wireframe_flag
};

@group(0) @binding(0)
var<uniform> cam: CameraUniform;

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
    @location(8) pbr_params: vec4<f32>, // x = metallic, y = roughness, z = emissive_strength, w = selected_flag
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) albedo: vec4<f32>,
    @location(4) pbr_params: vec4<f32>,
};

@vertex
fn vs_main(in: VertexIn, inst: InstanceIn) -> VertexOut {
    var out: VertexOut;
    let model = mat4x4<f32>(inst.model_c0, inst.model_c1, inst.model_c2, inst.model_c3);
    let world_p = model * vec4<f32>(in.position, 1.0);
    out.world_pos = world_p.xyz;
    out.world_normal = normalize((model * vec4<f32>(in.normal, 0.0)).xyz);
    out.uv = in.uv;
    out.albedo = inst.albedo;
    out.pbr_params = inst.pbr_params;
    out.clip_pos = cam.view_proj * world_p;
    return out;
}

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (3.14159265 * denom * denom + 0.0001);
}

fn geometry_schlick_ggx(n_dot_v: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    return n_dot_v / (n_dot_v * (1.0 - k) + k + 0.0001);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let base_color = in.albedo.rgb;
    if cam.fog_params.z > 0.5 {
        return vec4<f32>(base_color, in.albedo.a);
    }

    let n = normalize(in.world_normal);
    let v = normalize(cam.camera_pos.xyz - in.world_pos);
    let l = normalize(-cam.sun_dir.xyz);
    let h = normalize(v + l);

    let metallic = clamp(in.pbr_params.x, 0.0, 1.0);
    let roughness = clamp(in.pbr_params.y, 0.05, 1.0);
    let f0 = mix(vec3<f32>(0.04), base_color, metallic);

    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = max(dot(n, v), 0.001);
    let n_dot_h = max(dot(n, h), 0.0);

    let ndf = distribution_ggx(n_dot_h, roughness);
    let g = geometry_schlick_ggx(n_dot_v, roughness) * geometry_schlick_ggx(max(n_dot_l, 0.001), roughness);
    let f = fresnel_schlick(max(dot(h, v), 0.0), f0);

    let spec = (ndf * g * f) / (4.0 * n_dot_v * max(n_dot_l, 0.001) + 0.001);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    let direct = (kd * base_color / 3.14159265 + spec) * cam.sun_color.rgb * cam.sun_color.w * n_dot_l;

    let hemi = mix(cam.ambient_ground.rgb, cam.ambient_sky.rgb, n.y * 0.5 + 0.5);
    var color = direct + hemi * base_color * 0.35 + base_color * in.pbr_params.z;

    if in.pbr_params.w > 0.5 {
        let rim = pow(1.0 - n_dot_v, 2.2);
        color += vec3<f32>(0.90, 0.60, 0.20) * rim * 0.65;
    }

    let dist = length(cam.camera_pos.xyz - in.world_pos);
    let fog_factor = clamp(1.0 - exp(-max(0.0, dist - cam.fog_params.y) * cam.fog_params.x), 0.0, 1.0);
    color = mix(color, cam.fog_color.rgb, fog_factor);

    // ACES filmic approximation
    let mapped = (color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14);
    let gamma = pow(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    return vec4<f32>(gamma, in.albedo.a);
}
