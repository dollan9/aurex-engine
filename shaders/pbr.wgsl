struct CameraUniform {
    view_proj: mat4x4<f32>,
    light_view_projs: array<mat4x4<f32>, 3>,
    cascade_splits: vec4<f32>, // xyz = cascade 0/1/2 far distances, w = blend band fraction
    camera_pos: vec4<f32>,     // xyz = eye position, w = output_srgb_flag (1.0 for linear Unorm target, 0.0 for hardware sRGB target)
    camera_forward: vec4<f32>, // xyz = normalized forward, w = shadow_texel_size
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    ambient_sky: vec4<f32>,
    ambient_ground: vec4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>,     // x = density, y = start, z = unlit_flag, w = wireframe_flag
};

@group(0) @binding(0)
var<uniform> cam: CameraUniform;
@group(0) @binding(1)
var shadow_map: texture_depth_2d_array;
@group(0) @binding(2)
var shadow_sampler: sampler_comparison;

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
    @location(9) normal_c0: vec3<f32>,
    @location(10) normal_c1: vec3<f32>,
    @location(11) normal_c2: vec3<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) albedo: vec4<f32>,
    @location(4) pbr_params: vec4<f32>,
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

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let c = max(x, vec3<f32>(0.0));
    return clamp(
        (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14),
        vec3<f32>(0.0),
        vec3<f32>(1.0)
    );
}

fn safe_normalize(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let len_sq = dot(v, v);
    if len_sq > 1.0e-20 && len_sq < 1.0e30 {
        return v * inverseSqrt(len_sq);
    }
    return fallback;
}

@vertex
fn vs_main(in: VertexIn, inst: InstanceIn) -> VertexOut {
    var out: VertexOut;
    let model = mat4x4<f32>(inst.model_c0, inst.model_c1, inst.model_c2, inst.model_c3);
    let normal_mat = mat3x3<f32>(inst.normal_c0, inst.normal_c1, inst.normal_c2);
    let world_p = model * vec4<f32>(in.position, 1.0);
    let fallback_n = safe_normalize(in.normal, vec3<f32>(0.0, 1.0, 0.0));
    out.world_pos = world_p.xyz;
    out.world_normal = safe_normalize(normal_mat * in.normal, fallback_n);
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
    let m = clamp(1.0 - cos_theta, 0.0, 1.0);
    let m2 = m * m;
    let m5 = m2 * m2 * m;
    return f0 + (vec3<f32>(1.0) - f0) * m5;
}

fn fresnel_schlick_roughness(cos_theta: f32, f0: vec3<f32>, roughness: f32) -> vec3<f32> {
    let max_gloss = max(vec3<f32>(1.0 - roughness), f0);
    let m = clamp(1.0 - cos_theta, 0.0, 1.0);
    let m2 = m * m;
    let m5 = m2 * m2 * m;
    return f0 + (max_gloss - f0) * m5;
}

fn sample_cascade_pcf(
    cascade_idx: i32,
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    n_dot_l: f32,
) -> f32 {
    let cascade_f = f32(cascade_idx);
    let normal_offset = 0.018 * (1.0 + cascade_f * 1.15);
    let bias = max(0.0038 * (1.0 - n_dot_l), 0.0010) * (1.0 + cascade_f * 0.35);
    let light_clip = cam.light_view_projs[cascade_idx] * vec4<f32>(world_pos + normal * normal_offset, 1.0);
    let proj = light_clip.xyz / max(light_clip.w, 0.0001);
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, -proj.y * 0.5 + 0.5);
    let depth = proj.z - bias;

    let texel = cam.camera_forward.w;
    var acc = 0.0;
    for (var y: i32 = -1; y <= 1; y = y + 1) {
        for (var x: i32 = -1; x <= 1; x = x + 1) {
            let offset = vec2<f32>(f32(x), f32(y)) * texel * 1.35;
            acc += textureSampleCompareLevel(
                shadow_map,
                shadow_sampler,
                clamp(uv + offset, vec2<f32>(0.001), vec2<f32>(0.999)),
                cascade_idx,
                clamp(depth, 0.0, 1.0)
            );
        }
    }
    let pcf = acc / 9.0;
    let edge_fade = smoothstep(0.0, 0.05, min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y)));
    let valid_z = select(0.0, 1.0, proj.z >= 0.0 && proj.z <= 1.0);
    return mix(1.0, pcf, edge_fade * valid_z);
}

fn sample_shadow_pcf(world_pos: vec3<f32>, normal: vec3<f32>, n_dot_l: f32) -> f32 {
    let view_depth = max(dot(world_pos - cam.camera_pos.xyz, cam.camera_forward.xyz), 0.0);
    let s0 = cam.cascade_splits.x;
    let s1 = cam.cascade_splits.y;
    let s2 = cam.cascade_splits.z;
    if view_depth > s2 {
        return 1.0;
    }

    let blend_frac = clamp(cam.cascade_splits.w, 0.01, 0.35);
    var shadow = 1.0;

    if view_depth <= s0 {
        shadow = sample_cascade_pcf(0, world_pos, normal, n_dot_l);
        let blend_start = s0 * (1.0 - blend_frac);
        if view_depth > blend_start {
            let next_shadow = sample_cascade_pcf(1, world_pos, normal, n_dot_l);
            let t = clamp((view_depth - blend_start) / max(s0 - blend_start, 0.001), 0.0, 1.0);
            shadow = mix(shadow, next_shadow, t);
        }
    } else if view_depth <= s1 {
        shadow = sample_cascade_pcf(1, world_pos, normal, n_dot_l);
        let blend_start = s1 * (1.0 - blend_frac);
        if view_depth > blend_start {
            let next_shadow = sample_cascade_pcf(2, world_pos, normal, n_dot_l);
            let t = clamp((view_depth - blend_start) / max(s1 - blend_start, 0.001), 0.0, 1.0);
            shadow = mix(shadow, next_shadow, t);
        }
    } else {
        shadow = sample_cascade_pcf(2, world_pos, normal, n_dot_l);
        let fade_start = s2 * (1.0 - blend_frac);
        if view_depth > fade_start {
            let t = clamp((view_depth - fade_start) / max(s2 - fade_start, 0.001), 0.0, 1.0);
            shadow = mix(shadow, 1.0, t);
        }
    }

    return shadow;
}

fn shade_pbr_rgb(in: VertexOut) -> vec3<f32> {
    let output_srgb = cam.camera_pos.w > 0.5;
    if cam.fog_params.w > 0.5 {
        let wire_srgb = select(
            vec3<f32>(0.82, 0.90, 0.98),
            vec3<f32>(0.98, 0.72, 0.22),
            in.pbr_params.w > 0.5
        );
        let wire_lin = srgb_to_linear(wire_srgb);
        return select(wire_lin, wire_srgb, output_srgb);
    }
    let base_color = srgb_to_linear(in.albedo.rgb);
    if cam.fog_params.z > 0.5 {
        return select(base_color, linear_to_srgb(base_color), output_srgb);
    }

    let n = safe_normalize(in.world_normal, vec3<f32>(0.0, 1.0, 0.0));
    let v = safe_normalize(cam.camera_pos.xyz - in.world_pos, vec3<f32>(0.0, 0.0, 1.0));
    let l = safe_normalize(-cam.sun_dir.xyz, vec3<f32>(0.0, 1.0, 0.0));
    let h_sum = v + l;
    let h = safe_normalize(h_sum, n);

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
    let shadow = sample_shadow_pcf(in.world_pos, n, n_dot_l);
    let direct = (kd * base_color / 3.14159265 + spec) * cam.sun_color.rgb * cam.sun_color.w * n_dot_l * shadow;

    // Motivated cool studio sky fill from opposite quadrant for sculptural 3-face separation
    let l_fill = normalize(vec3<f32>(-l.x, 0.42, -l.z));
    let fill_diff = max(dot(n, l_fill), 0.0) * (1.0 - metallic) * base_color * cam.ambient_sky.rgb * 0.28;

    // Analytic UE5-style studio skylight specular IBL so metallic and satin props reflect sky & horizon
    let r_vec = reflect(-v, n);
    let sky_band = smoothstep(-0.15, 0.65, r_vec.y);
    let ry = r_vec.y * 3.8;
    let hor_glow = exp(-(ry * ry));
    let env_col = mix(cam.ambient_ground.rgb * 0.45, cam.ambient_sky.rgb * 0.88, sky_band)
        + cam.ambient_sky.rgb * hor_glow * 0.42;
    let f_ibl = fresnel_schlick_roughness(n_dot_v, f0, roughness);
    let env_spec = env_col * f_ibl * (1.0 - roughness * 0.62);

    let hemi = mix(cam.ambient_ground.rgb, cam.ambient_sky.rgb, n.y * 0.5 + 0.5);
    let kd_ibl = (vec3<f32>(1.0) - f_ibl) * (1.0 - metallic);
    var color = direct + fill_diff + kd_ibl * hemi * base_color * 0.34 + env_spec + base_color * in.pbr_params.z;

    if in.pbr_params.w > 0.5 {
        let rim = pow(clamp(1.0 - n_dot_v, 0.0001, 1.0), 2.2);
        color += vec3<f32>(0.90, 0.60, 0.20) * rim * 0.65;
    }

    let dist = length(cam.camera_pos.xyz - in.world_pos);
    let fog_factor = clamp(1.0 - exp(-max(0.0, dist - cam.fog_params.y) * cam.fog_params.x), 0.0, 1.0);
    color = mix(color, cam.fog_color.rgb, fog_factor);

    let mapped = aces_tonemap(color);
    return select(mapped, linear_to_srgb(mapped), output_srgb);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let out_rgb = shade_pbr_rgb(in);
    return vec4<f32>(out_rgb, 1.0);
}

@fragment
fn fs_main_transparent(in: VertexOut) -> @location(0) vec4<f32> {
    let out_rgb = shade_pbr_rgb(in);
    return vec4<f32>(out_rgb, clamp(in.albedo.a, 0.0, 1.0));
}
