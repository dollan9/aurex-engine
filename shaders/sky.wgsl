struct SkyUniform {
    inv_view_proj: mat4x4<f32>,
    zenith_color: vec4<f32>,
    horizon_color: vec4<f32>,
    ground_color: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_params: vec4<f32>,     // x = output_srgb_flag, y = horizon_glow_strength, z = horizon_softness, w = sun_disc_strength
    tonemap_params: vec4<f32>, // x = mode (0.0 = AgX, 1.0 = ACES Filmic), y = exposure, zw = reserved
};

@group(0) @binding(0)
var<uniform> sky: SkyUniform;

struct SkyOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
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
    let exposure = sanitize_f32(sky.tonemap_params.y, 0.0, 64.0, 1.0);
    let exposed = sanitize_non_neg_vec3(x, 1.0e6) * exposure;
    if sky.tonemap_params.x > 0.5 {
        return aces_tonemap(exposed);
    }
    return agx_tonemap(exposed);
}

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> SkyOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = positions[idx];
    var out: SkyOut;
    out.pos = vec4<f32>(p, 0.9999, 1.0);
    out.ndc = p;
    return out;
}

@fragment
fn fs_main(in: SkyOut) -> @location(0) vec4<f32> {
    let near_clip = sky.inv_view_proj * vec4<f32>(in.ndc, 0.0, 1.0);
    let far_clip = sky.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let near_w = select(near_clip.w, 1.0, abs(near_clip.w) < 1.0e-6);
    let far_w = select(far_clip.w, 1.0, abs(far_clip.w) < 1.0e-6);
    let ray_vec = (far_clip.xyz / far_w) - (near_clip.xyz / near_w);
    let ray_len_sq = dot(ray_vec, ray_vec);
    let view_dir = select(
        vec3<f32>(0.0, 0.0, -1.0),
        ray_vec * inverseSqrt(max(ray_len_sq, 1.0e-12)),
        ray_len_sq > 1.0e-12
    );

    let elevation = clamp(view_dir.y, -1.0, 1.0);

    // Horizon-anchored optical curves: both meet at sky.horizon_color at elevation == 0.0 with zero seam.
    let upper_factor = 1.0 - exp(-max(elevation, 0.0) * 3.2);
    let upper_norm = clamp(upper_factor / (1.0 - exp(-3.2)), 0.0, 1.0);
    let sky_hemi = mix(sky.horizon_color.rgb, sky.zenith_color.rgb, upper_norm);

    let lower_factor = 1.0 - exp(-max(-elevation, 0.0) * 5.0);
    let lower_norm = clamp(lower_factor / (1.0 - exp(-5.0)), 0.0, 1.0);
    let ground_hemi = mix(sky.horizon_color.rgb, sky.ground_color.rgb, lower_norm);

    let softness = max(sky.sky_params.z, 0.02);
    let hemi_blend = smoothstep(-softness, softness, elevation);
    var col = mix(ground_hemi, sky_hemi, hemi_blend);

    // Atmospheric Rayleigh/Mie horizon band glow without negative-base pow() undefined behavior.
    let h_scaled = elevation * 5.5;
    let horizon_band = exp(-(h_scaled * h_scaled));
    col += sky.horizon_color.rgb * horizon_band * max(sky.sky_params.y, 0.0);

    // Directional solar Mie scattering and anti-aliased sun disc.
    let sun_vec = -sky.sun_dir.xyz;
    let sun_len_sq = dot(sun_vec, sun_vec);
    if sun_len_sq > 1.0e-8 {
        let sun_forward = sun_vec * inverseSqrt(sun_len_sq);
        let cos_sun = clamp(dot(view_dir, sun_forward), 0.0, 1.0);
        let c2 = cos_sun * cos_sun;
        let c4 = c2 * c2;
        let c8 = c4 * c4;
        let c16 = c8 * c8;
        let c64 = c16 * c16 * c16 * c16;
        let mie_halo = c8 * 0.12 + c64 * 0.28;
        let sun_disc = smoothstep(0.9982, 0.9996, cos_sun) * 1.45;
        let horizon_occlusion = smoothstep(-0.05, 0.05, elevation);
        col += sky.sun_color.rgb * (mie_halo + sun_disc) * horizon_occlusion * max(sky.sky_params.w, 0.0);
    }

    let mapped = apply_tonemap(col);
    let out_rgb = select(mapped, linear_to_srgb(mapped), sky.sky_params.x > 0.5);
    return vec4<f32>(out_rgb, 1.0);
}
