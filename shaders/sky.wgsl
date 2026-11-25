struct SkyUniform {
    zenith_color: vec4<f32>,
    horizon_color: vec4<f32>,
    ground_color: vec4<f32>,
    sun_dir: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> sky: SkyUniform;

struct SkyOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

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
    let t = clamp(in.ndc.y * 0.5 + 0.5, 0.0, 1.0);
    let upper = mix(sky.horizon_color.rgb, sky.zenith_color.rgb, smoothstep(0.46, 0.98, t));
    var col = mix(sky.ground_color.rgb, upper, smoothstep(0.28, 0.54, t));
    // Subtle UE5-style atmospheric horizon band glow
    let horizon_band = exp(-pow((t - 0.50) * 9.0, 2.0));
    col += sky.horizon_color.rgb * horizon_band * 0.22;
    return vec4<f32>(col, 1.0);
}
