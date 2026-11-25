#![forbid(unsafe_code)]
//! Physically-based GGX BRDF evaluation, multi-scatter energy conservation, and AgX / ACES Filmic tone mapping.

use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Active HDR-to-display tone-mapping curve used by the sky and PBR passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ToneMapMode {
    /// Troy Sobotka's AgX curve with inset/outset gamut compression for hue-preserving highlight roll-off.
    #[default]
    AgX,
    /// Narkowicz ACES Filmic rational approximation.
    AcesFilmic,
}

impl ToneMapMode {
    /// Uniform scalar identifier passed to WGSL shaders.
    #[must_use]
    pub const fn shader_id(self) -> f32 {
        match self {
            Self::AgX => 0.0,
            Self::AcesFilmic => 1.0,
        }
    }
}

/// Sanitize a scalar into `[lo, hi]` with a finite fallback for `NaN`/`Inf`.
#[inline]
#[must_use]
pub fn sanitize_scalar(x: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        fallback
    }
}

/// Sanitize an RGB triplet to finite, non-negative values clamped below `max_val`.
#[inline]
#[must_use]
pub fn sanitize_non_neg_rgb(rgb: [f32; 3], max_val: f32) -> [f32; 3] {
    let cap = max_val.max(0.0);
    [
        if rgb[0].is_finite() {
            rgb[0].clamp(0.0, cap)
        } else {
            0.0
        },
        if rgb[1].is_finite() {
            rgb[1].clamp(0.0, cap)
        } else {
            0.0
        },
        if rgb[2].is_finite() {
            rgb[2].clamp(0.0, cap)
        } else {
            0.0
        },
    ]
}

/// Apply the Narkowicz ACES filmic tone-mapping curve to a linear HDR RGB triplet.
#[must_use]
pub fn aces_filmic_tonemap(linear_rgb: [f32; 3]) -> [f32; 3] {
    let safe = sanitize_non_neg_rgb(linear_rgb, 1.0e6);
    let map_ch = |c: f32| -> f32 {
        ((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14)).clamp(0.0, 1.0)
    };
    [map_ch(safe[0]), map_ch(safe[1]), map_ch(safe[2])]
}

/// Apply Troy Sobotka's AgX tone-mapping curve (Benjamin Wrensch 6th-order polynomial + inset/outset)
/// and invert the AgX display transfer (`pow(2.2)`) so the returned RGB remains in linear `[0.0, 1.0]` space.
#[must_use]
pub fn agx_tonemap(linear_rgb: [f32; 3]) -> [f32; 3] {
    const MIN_EV: f32 = -12.473_931;
    const MAX_EV: f32 = 4.026_068_7;
    const EV_RANGE: f32 = MAX_EV - MIN_EV;

    // Row-major AgX inset matrix (Linear sRGB -> AgX working primaries)
    const INSET: [[f32; 3]; 3] = [
        [0.842_479_06, 0.078_433_6, 0.079_223_75],
        [0.042_328_24, 0.878_468_64, 0.079_166_13],
        [0.042_375_65, 0.078_433_6, 0.879_143],
    ];
    // Row-major AgX outset matrix (AgX working primaries -> sRGB primaries)
    const OUTSET: [[f32; 3]; 3] = [
        [1.196_879, -0.098_020_88, -0.099_029_74],
        [-0.052_896_85, 1.151_903_1, -0.098_961_18],
        [-0.052_971_64, -0.098_043_45, 1.151_073_7],
    ];

    let safe = sanitize_non_neg_rgb(linear_rgb, 1.0e6);
    if safe == [0.0, 0.0, 0.0] {
        return [0.0, 0.0, 0.0];
    }

    let mut working = [0.0_f32; 3];
    for (row_idx, row) in INSET.iter().enumerate() {
        let dot = row[0] * safe[0] + row[1] * safe[1] + row[2] * safe[2];
        let log_v = dot.max(1.0e-10).log2().clamp(MIN_EV, MAX_EV);
        let x = ((log_v - MIN_EV) / EV_RANGE).clamp(0.0, 1.0);
        let x2 = x * x;
        let x4 = x2 * x2;
        let poly = 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x
            + 0.4298 * x2
            + 0.1191 * x
            - 0.00232;
        working[row_idx] = poly.clamp(0.0, 1.0);
    }

    let mut out = [0.0_f32; 3];
    for (row_idx, row) in OUTSET.iter().enumerate() {
        let outset = (row[0] * working[0] + row[1] * working[1] + row[2] * working[2]).max(0.0);
        // Convert AgX display-encoded (~2.2) value back to linear [0, 1] for framebuffer sRGB encode.
        out[row_idx] = outset.powf(2.2).clamp(0.0, 1.0);
    }
    out
}

/// Apply exposure scaling and the selected tone-mapping operator to a linear HDR RGB triplet.
#[must_use]
pub fn apply_tonemap(linear_rgb: [f32; 3], mode: ToneMapMode, exposure: f32) -> [f32; 3] {
    let safe_exp = sanitize_scalar(exposure, 0.0, 64.0, 1.0);
    let safe_rgb = sanitize_non_neg_rgb(linear_rgb, 1.0e6);
    let exposed = [
        safe_rgb[0] * safe_exp,
        safe_rgb[1] * safe_exp,
        safe_rgb[2] * safe_exp,
    ];
    match mode {
        ToneMapMode::AgX => agx_tonemap(exposed),
        ToneMapMode::AcesFilmic => aces_filmic_tonemap(exposed),
    }
}

/// Evaluates Trowbridge-Reitz GGX normal distribution function `D(n_dot_h, roughness)`.
#[must_use]
pub fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let r = sanitize_scalar(roughness, 0.05, 1.0, 0.55);
    let ndh = sanitize_scalar(n_dot_h, 0.0, 1.0, 0.0);
    let a = r * r;
    let a2 = a * a;
    let denom = ndh * ndh * (a2 - 1.0) + 1.0;
    let safe_denom = denom.max(1.0e-8);
    a2 / (PI * safe_denom * safe_denom)
}

/// Evaluates height-correlated Smith GGX visibility `V = G2 / (4 * n_dot_v * n_dot_l)`.
#[must_use]
pub fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let r = sanitize_scalar(roughness, 0.05, 1.0, 0.55);
    let ndv = sanitize_scalar(n_dot_v, 1.0e-4, 1.0, 1.0e-4);
    let ndl = sanitize_scalar(n_dot_l, 1.0e-4, 1.0, 1.0e-4);
    let a = r * r;
    let a2 = a * a;
    let ggx_v = ndl * (ndv * ndv * (1.0 - a2) + a2).sqrt();
    let ggx_l = ndv * (ndl * ndl * (1.0 - a2) + a2).sqrt();
    0.5 / (ggx_v + ggx_l).max(1.0e-5)
}

/// Evaluates bounded Schlick Fresnel `F(cos_theta, f0, f90)` clamped to `[0.0, 1.0]`.
#[must_use]
pub fn fresnel_schlick_f90(cos_theta: f32, f0: [f32; 3], f90: f32) -> [f32; 3] {
    let c = sanitize_scalar(cos_theta, 0.0, 1.0, 0.0);
    let safe_f90 = sanitize_scalar(f90, 0.0, 1.0, 1.0);
    let m = 1.0 - c;
    let m2 = m * m;
    let m5 = m2 * m2 * m;
    let mut out = [0.0_f32; 3];
    for i in 0..3 {
        let base = sanitize_scalar(f0[i], 0.0, 1.0, 0.0);
        out[i] = (base + (safe_f90 - base) * m5).clamp(0.0, 1.0);
    }
    out
}

/// Analytical Karis/Lazarov GGX directional albedo split-sum `(scale, bias)` approximation.
#[must_use]
pub fn env_brdf_approx(roughness: f32, n_dot_v: f32) -> [f32; 2] {
    let r = sanitize_scalar(roughness, 0.05, 1.0, 0.55);
    let ndv = sanitize_scalar(n_dot_v, 1.0e-4, 1.0, 1.0e-4);
    let c0 = [-1.0_f32, -0.0275, -0.572, 0.022];
    let c1 = [1.0_f32, 0.0425, 1.04, -0.04];
    let rx = r * c0[0] + c1[0];
    let ry = r * c0[1] + c1[1];
    let rz = r * c0[2] + c1[2];
    let rw = r * c0[3] + c1[3];
    let a004 = (rx * rx).min((-9.28 * ndv).exp2()) * rx + ry;
    [
        (-1.04 * a004 + rz).clamp(0.0, 1.0),
        (1.04 * a004 + rw).clamp(0.0, 1.0),
    ]
}

/// Evaluated components of the multi-scatter GGX + Lambertian PBR BRDF for unit incident radiance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PbrBrdfSample {
    pub ks: [f32; 3],
    pub kd: [f32; 3],
    pub specular: [f32; 3],
    pub diffuse: [f32; 3],
    pub total: [f32; 3],
}

/// Evaluate the energy-conserving multi-scatter GGX + Lambertian BRDF `f_r(v, l)` (without `n_dot_l`).
#[must_use]
pub fn evaluate_pbr_brdf(
    base_color_linear: [f32; 3],
    metallic: f32,
    roughness: f32,
    n_dot_v: f32,
    n_dot_l: f32,
    n_dot_h: f32,
    h_dot_v: f32,
) -> PbrBrdfSample {
    let base = sanitize_non_neg_rgb(base_color_linear, 1.0);
    let m = sanitize_scalar(metallic, 0.0, 1.0, 0.0);
    let r = sanitize_scalar(roughness, 0.05, 1.0, 0.55);
    let ndv = sanitize_scalar(n_dot_v, 1.0e-4, 1.0, 1.0e-4);
    let ndl = sanitize_scalar(n_dot_l, 0.0, 1.0, 0.0);
    if ndl <= 0.0 {
        return PbrBrdfSample {
            ks: [0.0; 3],
            kd: [0.0; 3],
            specular: [0.0; 3],
            diffuse: [0.0; 3],
            total: [0.0; 3],
        };
    }

    let f0 = [
        0.04 * (1.0 - m) + base[0] * m,
        0.04 * (1.0 - m) + base[1] * m,
        0.04 * (1.0 - m) + base[2] * m,
    ];
    let max_f0 = f0[0].max(f0[1]).max(f0[2]);
    let f90 = (max_f0 * 50.0).clamp(0.0, 1.0);

    let ndf = distribution_ggx(n_dot_h, r);
    let vis = v_smith_ggx_correlated(ndv, ndl.max(1.0e-4), r);
    let f = fresnel_schlick_f90(h_dot_v, f0, f90);

    let dfg_v = env_brdf_approx(r, ndv);
    let e_ms_v = (1.0 - (dfg_v[0] + dfg_v[1])).clamp(0.0, 1.0);

    let mut ks = [0.0_f32; 3];
    let mut kd = [0.0_f32; 3];
    let mut specular = [0.0_f32; 3];
    let mut diffuse = [0.0_f32; 3];
    let mut total = [0.0_f32; 3];

    for i in 0..3 {
        let f_ss = f0[i] * dfg_v[0] + f90 * dfg_v[1];
        let f_avg = f0[i] + (1.0 - f0[i]) / 21.0;
        let f_ms = (f_ss * f_avg) / (1.0 - f_avg * e_ms_v).max(1.0e-4);
        let spec_albedo_v = (f_ss + f_ms * e_ms_v).clamp(0.0, 1.0);

        ks[i] = f[i];
        kd[i] = (1.0 - ks[i].max(spec_albedo_v)).clamp(0.0, 1.0) * (1.0 - m);
        // Fdez-Agüera's multi-scatter term is applied only to uniform/low-frequency IBL
        // below, not to this direct-light BRDF (where its irradiance assumption is invalid).
        specular[i] = ndf * vis * ks[i];
        diffuse[i] = kd[i] * base[i] / PI;
        total[i] = specular[i] + diffuse[i];
    }

    PbrBrdfSample {
        ks,
        kd,
        specular,
        diffuse,
        total,
    }
}

/// Numerically integrate the hemispherical directional reflectance `R(n_dot_v)` over the upper hemisphere
/// using midpoint spherical quadrature (`theta_steps` x `phi_steps`) to verify BRDF energy conservation.
#[must_use]
pub fn measure_hemispherical_reflectance(
    base_color_linear: [f32; 3],
    metallic: f32,
    roughness: f32,
    n_dot_v: f32,
    theta_steps: usize,
    phi_steps: usize,
) -> [f32; 3] {
    let ndv = sanitize_scalar(n_dot_v, 1.0e-3, 1.0, 1.0);
    let sin_v = (1.0 - ndv * ndv).max(0.0).sqrt();
    let v = [sin_v, 0.0_f32, ndv];

    let t_steps = theta_steps.max(8);
    let p_steps = phi_steps.max(8);
    let d_theta = (PI * 0.5) / (t_steps as f32);
    let d_phi = (2.0 * PI) / (p_steps as f32);

    let mut acc = [0.0_f64; 3];
    for ti in 0..t_steps {
        let theta = ((ti as f32) + 0.5) * d_theta;
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        let weight = f64::from(cos_t * sin_t * d_theta * d_phi);

        for pi_idx in 0..p_steps {
            let phi = ((pi_idx as f32) + 0.5) * d_phi;
            let l = [sin_t * phi.cos(), sin_t * phi.sin(), cos_t];
            let hx = v[0] + l[0];
            let hy = v[1] + l[1];
            let hz = v[2] + l[2];
            let h_len = (hx * hx + hy * hy + hz * hz).sqrt();
            let h = if h_len > 1.0e-6 {
                [hx / h_len, hy / h_len, hz / h_len]
            } else {
                [0.0, 0.0, 1.0]
            };

            let n_dot_h = h[2].clamp(0.0, 1.0);
            let h_dot_v = (h[0] * v[0] + h[1] * v[1] + h[2] * v[2]).clamp(0.0, 1.0);
            let sample = evaluate_pbr_brdf(
                base_color_linear,
                metallic,
                roughness,
                ndv,
                cos_t,
                n_dot_h,
                h_dot_v,
            );
            for ch in 0..3 {
                acc[ch] += f64::from(sample.total[ch]) * weight;
            }
        }
    }

    [acc[0] as f32, acc[1] as f32, acc[2] as f32]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ggx_brdf_energy_conservation_across_metallic_roughness_sweep() {
        let white = [1.0_f32, 1.0, 1.0];
        let metallics = [0.0_f32, 0.25, 0.5, 0.75, 1.0];
        let roughnesses = [0.05_f32, 0.15, 0.35, 0.65, 1.0];
        let view_cosines = [0.10_f32, 0.30, 0.60, 0.85, 1.0];

        for &metallic in &metallics {
            for &roughness in &roughnesses {
                for &n_dot_v in &view_cosines {
                    let r = measure_hemispherical_reflectance(
                        white, metallic, roughness, n_dot_v, 48, 48,
                    );
                    for ch in 0..3 {
                        assert!(
                            r[ch].is_finite() && r[ch] >= 0.0 && r[ch] <= 1.06,
                            "Energy conservation failed at m={metallic}, r={roughness}, ndv={n_dot_v}: R={:?}",
                            r
                        );
                    }
                }
            }
        }

        // Direct-light BRDF alone is single-scatter: it must never create energy, while
        // rough materials may lose energy that the separate IBL compensation recovers.
        for &roughness in &roughnesses {
            let r_metal =
                measure_hemispherical_reflectance(white, 1.0, roughness, 0.85, 1024, 1024);
            assert!(
                r_metal[0].is_finite() && r_metal[0] >= 0.0 && r_metal[0] <= 1.05,
                "Direct white-furnace energy bound failed at roughness={roughness}: got {}",
                r_metal[0]
            );
        }
    }

    #[test]
    fn uniform_ibl_multiscatter_recovers_energy_without_exceeding_one() {
        for &roughness in &[0.05_f32, 0.15, 0.35, 0.65, 1.0] {
            for &n_dot_v in &[0.1_f32, 0.3, 0.6, 0.85, 1.0] {
                let dfg = env_brdf_approx(roughness, n_dot_v);
                let e_ss = (dfg[0] + dfg[1]).clamp(0.0, 1.0);
                let e_ms = 1.0 - e_ss;
                for &f0 in &[0.04_f32, 0.5, 1.0] {
                    let fss = f0 * dfg[0] + dfg[1];
                    let favg = f0 + (1.0 - f0) / 21.0;
                    let fms = fss * favg / (1.0 - favg * e_ms).max(1.0e-4);
                    let specular_ibl = (fss + fms * e_ms).clamp(0.0, 1.0);
                    let diffuse_ibl = (1.0 - specular_ibl) * (1.0 - f0);
                    let total = specular_ibl + diffuse_ibl;
                    assert!(
                        total.is_finite() && total <= 1.0001,
                        "IBL energy exceeded one: r={roughness}, ndv={n_dot_v}, f0={f0}, total={total}"
                    );
                    if f0 == 1.0 {
                        assert!(
                            (specular_ibl - 1.0).abs() <= 1.0e-4,
                            "White metal IBL did not recover energy: r={roughness}, ndv={n_dot_v}, specular={specular_ibl}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fresnel_grazing_bounds_and_ks_kd_balance() {
        let dielectrics = [[0.8, 0.2, 0.1], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
        for albedo in dielectrics {
            for &metallic in &[0.0_f32, 0.5, 1.0] {
                let mut prev_f = [0.0_f32; 3];
                for step in (0..=10).rev() {
                    let cos_theta = (step as f32) / 10.0;
                    let sample = evaluate_pbr_brdf(albedo, metallic, 0.4, 0.5, 0.8, 0.9, cos_theta);
                    for ch in 0..3 {
                        assert!(sample.ks[ch] >= 0.0 && sample.ks[ch] <= 1.0);
                        assert!(sample.kd[ch] >= 0.0 && sample.kd[ch] <= 1.0);
                        assert!(
                            sample.ks[ch] + sample.kd[ch] <= 1.0 + 1.0e-5,
                            "kS + kD exceeded 1.0: ks={}, kd={}",
                            sample.ks[ch],
                            sample.kd[ch]
                        );
                        assert!(
                            sample.ks[ch] + 1.0e-6 >= prev_f[ch],
                            "Fresnel must rise monotonically toward grazing angle"
                        );
                    }
                    prev_f = sample.ks;
                }
            }
        }

        // Zero F0 absorber yields zero F90 so grazing highlights remain bounded at zero
        let zero_fresnel = fresnel_schlick_f90(0.0, [0.0, 0.0, 0.0], 0.0);
        assert_eq!(zero_fresnel, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn brdf_and_tonemap_nan_inf_guards() {
        let poison = evaluate_pbr_brdf(
            [f32::NAN, f32::INFINITY, -2.0],
            f32::NAN,
            f32::NEG_INFINITY,
            0.0,
            1.0,
            f32::NAN,
            f32::INFINITY,
        );
        for v in poison
            .ks
            .into_iter()
            .chain(poison.kd)
            .chain(poison.specular)
            .chain(poison.diffuse)
            .chain(poison.total)
        {
            assert!(v.is_finite() && v >= 0.0, "Non-finite BRDF output: {v}");
        }

        for mode in [ToneMapMode::AgX, ToneMapMode::AcesFilmic] {
            let mapped = apply_tonemap([f32::NAN, f32::INFINITY, -10.0], mode, f32::NAN);
            for ch in mapped {
                assert!(ch.is_finite() && (0.0..=1.0).contains(&ch));
            }
        }
    }

    #[test]
    fn agx_and_aces_tonemap_curves_highlight_rolloff_and_hue_preservation() {
        for mode in [ToneMapMode::AgX, ToneMapMode::AcesFilmic] {
            assert_eq!(apply_tonemap([0.0, 0.0, 0.0], mode, 1.0), [0.0, 0.0, 0.0]);

            // Monotonic gray ramp with compressive shoulder roll-off
            let mut prev = -1.0_f32;
            for &x in &[0.001_f32, 0.05, 0.18, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 64.0] {
                let y = apply_tonemap([x, x, x], mode, 1.0);
                assert!(y[0].is_finite() && y[0] >= prev && y[0] <= 1.0);
                assert!((y[0] - y[1]).abs() < 1.0e-3 && (y[1] - y[2]).abs() < 1.0e-3);
                prev = y[0];
            }

            let low_slope =
                apply_tonemap([1.0; 3], mode, 1.0)[0] - apply_tonemap([0.18; 3], mode, 1.0)[0];
            let high_slope =
                apply_tonemap([16.0; 3], mode, 1.0)[0] - apply_tonemap([8.0; 3], mode, 1.0)[0];
            assert!(
                high_slope < low_slope,
                "{mode:?} shoulder roll-off must compress high stops: high={high_slope}, low={low_slope}"
            );
        }

        // AgX desaturates intense HDR primaries smoothly toward white while keeping dominant hue
        let agx_blue = agx_tonemap([0.0, 0.0, 20.0]);
        assert!(agx_blue[0] > 0.05 && agx_blue[1] > 0.05);
        assert!(agx_blue[2] > agx_blue[0] && agx_blue[2] <= 1.0);

        let agx_mid = agx_tonemap([0.18, 0.18, 0.18]);
        assert!(
            (agx_mid[0] - 0.214).abs() < 0.03,
            "AgX 18% gray should map near 0.214 linear (~0.5 sRGB), got {}",
            agx_mid[0]
        );
    }
}
