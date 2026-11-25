struct SkyUniform {
    inv_view_proj: mat4x4<f32>,
    zenith_color: vec4<f32>,
    horizon_color: vec4<f32>,
    ground_color: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_params: vec4<f32>, // x = output_srgb_flag, y = horizon_glow_strength, z = horizon_softness, w = sun_disc_strength
};

@group(0) @binding(0)
var<uniform> sky: SkyUniform;

struct SkyOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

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

    let mapped = aces_tonemap(max(col, vec3<f32>(0.0)));
    let out_rgb = select(mapped, linear_to_srgb(mapped), sky.sky_params.x > 0.5);
    return vec4<f32>(out_rgb, 1.0);
}
