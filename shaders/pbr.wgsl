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
    tonemap_params: vec4<f32>, // x = mode (0.0 = AgX, 1.0 = ACES Filmic), y = exposure, zw = reserved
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

fn is_finite_f32(x: f32) -> bool {
    return x >= -1.0e20 && x <= 1.0e20;
}

fn sanitize_f32(x: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    return select(fallback, clamp(x, lo, hi), is_finite_f32(x));
}

fn sanitize_non_neg_vec3(v: vec3<f32>, max_val: f32) -> vec3<f32> {
    return vec3<f32>(
        sanitize_f32(v.x, 0.0, max_val, 0.0),
        sanitize_f32(v.y, 0.0, max_val, 0.0),
        sanitize_f32(v.z, 0.0, max_val, 0.0)
    );
}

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
    let c = sanitize_non_neg_vec3(x, 1.0e6);
    return clamp(
        (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14),
        vec3<f32>(0.0),
        vec3<f32>(1.0)
    );
}

fn agx_default_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return clamp(
        15.5 * x4 * x2
            - 40.14 * x4 * x
            + 31.96 * x4
            - 6.868 * x2 * x
            + 0.4298 * x2
            + 0.1191 * x
            - 0.00232,
        vec3<f32>(0.0),
        vec3<f32>(1.0)
    );
}

fn agx_tonemap(x: vec3<f32>) -> vec3<f32> {
    let safe = sanitize_non_neg_vec3(x, 1.0e6);
    if all(safe == vec3<f32>(0.0)) {
        return vec3<f32>(0.0);
    }

    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.84247906, 0.04232824, 0.04237565),
        vec3<f32>(0.07843360, 0.87846864, 0.07843360),
        vec3<f32>(0.07922375, 0.07916613, 0.87914297)
    );
    let agx_mat_inv = mat3x3<f32>(
        vec3<f32>(1.1968790, -0.05289685, -0.05297164),
        vec3<f32>(-0.09802088, 1.1519031, -0.09804345),
        vec3<f32>(-0.09902974, -0.09896118, 1.1510737)
    );

    let min_ev = -12.473931;
    let max_ev = 4.0260687;
    var val = agx_mat * safe;
    val = clamp(log2(max(val, vec3<f32>(1.0e-10))), vec3<f32>(min_ev), vec3<f32>(max_ev));
    val = clamp((val - min_ev) / (max_ev - min_ev), vec3<f32>(0.0), vec3<f32>(1.0));
    val = agx_default_contrast_approx(val);
    val = max(agx_mat_inv * val, vec3<f32>(0.0));
    return clamp(pow(val, vec3<f32>(2.2)), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn apply_tonemap(x: vec3<f32>) -> vec3<f32> {
    let exposure = sanitize_f32(cam.tonemap_params.y, 0.0, 64.0, 1.0);
    let exposed = sanitize_non_neg_vec3(x, 1.0e6) * exposure;
    if cam.tonemap_params.x > 0.5 {
        return aces_tonemap(exposed);
    }
    return agx_tonemap(exposed);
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
    return a2 / max(3.14159265 * denom * denom, 1.0e-6);
}

fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let ggx_v = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let ggx_l = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / max(ggx_v + ggx_l, 1.0e-5);
}

fn fresnel_schlick_f90(cos_theta: f32, f0: vec3<f32>, f90: f32) -> vec3<f32> {
    let m = clamp(1.0 - cos_theta, 0.0, 1.0);
    let m2 = m * m;
    let m5 = m2 * m2 * m;
    return clamp(f0 + (vec3<f32>(f90) - f0) * m5, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn env_brdf_approx(roughness: f32, n_dot_v: f32) -> vec2<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    return clamp(vec2<f32>(-1.04, 1.04) * a004 + r.zw, vec2<f32>(0.0), vec2<f32>(1.0));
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
    let albedo_srgb = vec3<f32>(
        sanitize_f32(in.albedo.r, 0.0, 1.0, 0.78),
        sanitize_f32(in.albedo.g, 0.0, 1.0, 0.80),
        sanitize_f32(in.albedo.b, 0.0, 1.0, 0.84)
    );
    let base_color = clamp(srgb_to_linear(albedo_srgb), vec3<f32>(0.0), vec3<f32>(1.0));
    if cam.fog_params.z > 0.5 {
        return select(base_color, linear_to_srgb(base_color), output_srgb);
    }

    let n = safe_normalize(in.world_normal, vec3<f32>(0.0, 1.0, 0.0));
    let v = safe_normalize(cam.camera_pos.xyz - in.world_pos, vec3<f32>(0.0, 0.0, 1.0));
    let l = safe_normalize(-cam.sun_dir.xyz, vec3<f32>(0.0, 1.0, 0.0));
    let h = safe_normalize(v + l, n);

    let metallic = sanitize_f32(in.pbr_params.x, 0.0, 1.0, 0.0);
    let roughness = sanitize_f32(in.pbr_params.y, 0.05, 1.0, 0.55);
    let emissive = sanitize_f32(in.pbr_params.z, 0.0, 1.0e4, 0.0);
    let f0 = mix(vec3<f32>(0.04), base_color, metallic);
    let f90 = clamp(max(f0.r, max(f0.g, f0.b)) * 50.0, 0.0, 1.0);

    let n_dot_l = clamp(dot(n, l), 0.0, 1.0);
    let n_dot_v = clamp(dot(n, v), 1.0e-4, 1.0);
    let n_dot_h = clamp(dot(n, h), 0.0, 1.0);
    let h_dot_v = clamp(dot(h, v), 0.0, 1.0);

    let dfg_v = env_brdf_approx(roughness, n_dot_v);
    let e_ss_v = clamp(dfg_v.x + dfg_v.y, 0.05, 1.0);
    // The split-sum albedo is approximate; do not let its compensation amplify energy.
    let energy_comp = min(vec3<f32>(1.0) + f0 * (1.0 / e_ss_v - 1.0), vec3<f32>(1.0));

    // Fdez-Aguera multi-scatter directional specular albedo (spec_ibl + kd_ibl <= 1.0)
    let f_ss = f0 * dfg_v.x + vec3<f32>(f90 * dfg_v.y);
    let e_ms = clamp(1.0 - (dfg_v.x + dfg_v.y), 0.0, 1.0);
    let f_avg = f0 + (vec3<f32>(1.0) - f0) / 21.0;
    let f_ms = (f_ss * f_avg) / max(vec3<f32>(1.0) - f_avg * e_ms, vec3<f32>(1.0e-4));
    let spec_ibl = clamp(f_ss + f_ms * e_ms, vec3<f32>(0.0), vec3<f32>(1.0));
    let kd_ibl = clamp(vec3<f32>(1.0) - spec_ibl, vec3<f32>(0.0), vec3<f32>(1.0)) * (1.0 - metallic);

    let ndf = distribution_ggx(n_dot_h, roughness);
    let vis = v_smith_ggx_correlated(n_dot_v, max(n_dot_l, 1.0e-4), roughness);
    let ks = fresnel_schlick_f90(h_dot_v, f0, f90);
    let kd = clamp(vec3<f32>(1.0) - max(ks, spec_ibl), vec3<f32>(0.0), vec3<f32>(1.0)) * (1.0 - metallic);
    let spec = (ndf * vis) * ks * energy_comp;

    let sun_rgb = sanitize_non_neg_vec3(cam.sun_color.rgb, 1.0e4);
    let sun_intensity = sanitize_f32(cam.sun_color.w, 0.0, 1.0e4, 1.0);
    let shadow = sample_shadow_pcf(in.world_pos, n, n_dot_l);
    let direct = (kd * base_color / 3.14159265 + spec) * sun_rgb * sun_intensity * n_dot_l * shadow;

    // Motivated cool studio sky fill from opposite quadrant with energy-conserving Fresnel balance
    let l_fill = safe_normalize(vec3<f32>(-l.x, 0.42, -l.z), vec3<f32>(0.0, 1.0, 0.0));
    let h_fill = safe_normalize(v + l_fill, n);
    let ks_fill = fresnel_schlick_f90(clamp(dot(h_fill, v), 0.0, 1.0), f0, f90);
    let kd_fill = clamp(vec3<f32>(1.0) - max(ks_fill, spec_ibl), vec3<f32>(0.0), vec3<f32>(1.0)) * (1.0 - metallic);
    let fill_diff = max(dot(n, l_fill), 0.0) * kd_fill * base_color * cam.ambient_sky.rgb * 0.28;

    // Analytic studio skylight specular IBL with roughness-filtered lobe blending toward hemisphere irradiance
    let r_vec = reflect(-v, n);
    let sky_band = smoothstep(-0.15, 0.65, r_vec.y);
    let ry = r_vec.y * 3.8;
    let hor_glow = exp(-(ry * ry));
    let env_col_sharp = mix(cam.ambient_ground.rgb * 0.45, cam.ambient_sky.rgb * 0.88, sky_band)
        + cam.ambient_sky.rgb * hor_glow * 0.42;
    let hemi = mix(cam.ambient_ground.rgb, cam.ambient_sky.rgb, n.y * 0.5 + 0.5);
    let env_col = mix(env_col_sharp, hemi * 0.72, roughness * roughness * 0.75);
    let env_spec = env_col * spec_ibl;

    var color = direct + fill_diff + kd_ibl * hemi * base_color * 0.34 + env_spec + base_color * emissive;

    if in.pbr_params.w > 0.5 {
        let rim = pow(clamp(1.0 - n_dot_v, 0.0001, 1.0), 2.2);
        color += vec3<f32>(0.90, 0.60, 0.20) * rim * 0.65;
    }

    let dist = length(cam.camera_pos.xyz - in.world_pos);
    let fog_factor = clamp(1.0 - exp(-max(0.0, dist - cam.fog_params.y) * cam.fog_params.x), 0.0, 1.0);
    color = mix(sanitize_non_neg_vec3(color, 1.0e6), cam.fog_color.rgb, fog_factor);

    let mapped = apply_tonemap(color);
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
    return vec4<f32>(out_rgb, sanitize_f32(in.albedo.a, 0.0, 1.0, 1.0));
}
