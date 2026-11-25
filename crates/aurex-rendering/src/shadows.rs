#![forbid(unsafe_code)]

use crate::camera::{CameraProjection, ViewportCamera};
use glam::{Mat4, Vec3, Vec4};

/// Number of directional shadow map cascades rendered per frame.
pub const SHADOW_CASCADE_COUNT: usize = 3;

/// Resolution (width and height in texels) of each cascade layer.
pub const SHADOW_MAP_RESOLUTION: u32 = 2048;

/// Maximum view-space distance covered by the furthest directional shadow cascade.
pub const MAX_SHADOW_DISTANCE: f32 = 140.0;

/// Practical logarithmic-linear cascade split lambda (`0.0` = uniform, `1.0` = logarithmic).
pub const DEFAULT_CSM_LAMBDA: f32 = 0.78;

/// Fractional overlap band at the far end of each cascade for smooth cascade transitions.
pub const DEFAULT_CASCADE_BLEND_FRACTION: f32 = 0.12;

/// Light-space projection data for a single directional shadow cascade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowCascade {
    pub split_near: f32,
    pub split_far: f32,
    pub half_extent: f32,
    pub light_view: Mat4,
    pub light_proj: Mat4,
    pub light_view_proj: Mat4,
}

/// Complete 3-cascade directional shadow set for one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CascadedShadowSet {
    pub cascades: [ShadowCascade; SHADOW_CASCADE_COUNT],
    pub split_distances: [f32; SHADOW_CASCADE_COUNT],
}

/// Compute practical logarithmic-linear split far distances for `SHADOW_CASCADE_COUNT` cascades.
#[must_use]
pub fn compute_cascade_splits(near: f32, far: f32, lambda: f32) -> [f32; SHADOW_CASCADE_COUNT] {
    let safe_near = near.max(0.1);
    let safe_far = far.clamp(safe_near + 6.0, MAX_SHADOW_DISTANCE);
    let blend = lambda.clamp(0.0, 1.0);
    let ratio = safe_far / safe_near;

    let mut splits = [safe_far; SHADOW_CASCADE_COUNT];
    for (idx, split_out) in splits.iter_mut().enumerate() {
        let p = (idx + 1) as f32 / (SHADOW_CASCADE_COUNT as f32);
        let log_split = safe_near * ratio.powf(p);
        let uniform_split = safe_near + (safe_far - safe_near) * p;
        *split_out = blend * log_split + (1.0 - blend) * uniform_split;
    }
    splits[SHADOW_CASCADE_COUNT - 1] = safe_far;
    splits
}

/// Compute origin-anchored, texel-snapped directional shadow view matrix for one cascade.
#[must_use]
pub fn stable_shadow_view(
    focus: Vec3,
    light_dir: Vec3,
    light_up: Vec3,
    half_extent: f32,
    resolution: u32,
) -> Mat4 {
    let pullback = half_extent.max(13.0) * 2.0;
    stable_shadow_view_with_pullback(
        focus,
        light_dir,
        light_up,
        half_extent,
        resolution,
        pullback,
    )
}

#[must_use]
fn stable_shadow_view_with_pullback(
    focus: Vec3,
    light_dir: Vec3,
    light_up: Vec3,
    half_extent: f32,
    resolution: u32,
    pullback: f32,
) -> Mat4 {
    let dir = if light_dir.length_squared() > 1.0e-12 {
        light_dir.normalize()
    } else {
        -Vec3::Y
    };
    let up = if dir.dot(light_up.normalize_or_zero()).abs() > 0.99 {
        if dir.y.abs() > 0.98 { Vec3::Z } else { Vec3::Y }
    } else {
        light_up
    };
    let origin_view = glam::camera::rh::view::look_at_mat4(Vec3::ZERO, dir, up);
    let texel = (half_extent * 2.0) / resolution.max(1) as f32;
    let snapped_focus = if texel > 0.0 {
        let light_space_focus = origin_view.transform_point3(focus);
        let snapped_light_space = Vec3::new(
            (light_space_focus.x / texel).round() * texel,
            (light_space_focus.y / texel).round() * texel,
            (light_space_focus.z / texel).round() * texel,
        );
        origin_view
            .transpose()
            .transform_point3(snapped_light_space)
    } else {
        focus
    };
    glam::camera::rh::view::look_at_mat4(snapped_focus - dir * pullback, snapped_focus, up)
}

/// Compute all 3 origin-anchored, texel-snapped directional shadow cascade matrices for `camera`.
#[must_use]
pub fn compute_cascaded_shadow_matrices(
    camera: &ViewportCamera,
    aspect: f32,
    sun_dir: Vec3,
    resolution: u32,
) -> CascadedShadowSet {
    let safe_aspect = if aspect.is_finite() && aspect > 0.01 {
        aspect
    } else {
        1.0
    };
    let (cam_near, cam_far) = match camera.projection {
        CameraProjection::Perspective { near, far, .. } => (near, far),
        CameraProjection::Orthographic { near, far, .. } => (near.max(0.1), far),
    };
    let split_distances = compute_cascade_splits(cam_near, cam_far, DEFAULT_CSM_LAMBDA);

    let light_dir = sun_dir.normalize_or_zero();
    let light_up = if light_dir.y.abs() > 0.98 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let cam_view = camera.view_matrix();

    let mut cascades = [ShadowCascade {
        split_near: 0.0,
        split_far: 0.0,
        half_extent: 1.0,
        light_view: Mat4::IDENTITY,
        light_proj: Mat4::IDENTITY,
        light_view_proj: Mat4::IDENTITY,
    }; SHADOW_CASCADE_COUNT];

    let mut prev_split = cam_near.max(0.1);
    for idx in 0..SHADOW_CASCADE_COUNT {
        let split_far = split_distances[idx].max(prev_split + 0.5);
        let (center, radius) =
            cascade_bounding_sphere(camera, cam_view, safe_aspect, prev_split, split_far);
        // Quantize bounding-sphere radius to 1/16 m so camera rotation does not jitter texel scale.
        let half_extent = ((radius * 16.0).ceil() / 16.0).max(2.0);
        let pullback = half_extent * 2.0;
        let light_view = stable_shadow_view_with_pullback(
            center,
            light_dir,
            light_up,
            half_extent,
            resolution,
            pullback,
        );
        let light_proj = glam::camera::rh::proj::directx::orthographic(
            -half_extent,
            half_extent,
            -half_extent,
            half_extent,
            0.5,
            pullback * 2.0,
        );
        cascades[idx] = ShadowCascade {
            split_near: prev_split,
            split_far,
            half_extent,
            light_view,
            light_proj,
            light_view_proj: light_proj * light_view,
        };
        prev_split = split_far;
    }

    CascadedShadowSet {
        cascades,
        split_distances,
    }
}

fn cascade_bounding_sphere(
    camera: &ViewportCamera,
    cam_view: Mat4,
    aspect: f32,
    split_near: f32,
    split_far: f32,
) -> (Vec3, f32) {
    let slice_proj = match camera.projection {
        CameraProjection::Perspective { fov_deg, .. } => {
            let safe_fov = fov_deg.clamp(5.0, 170.0).to_radians();
            glam::camera::rh::proj::directx::perspective(safe_fov, aspect, split_near, split_far)
        }
        CameraProjection::Orthographic { half_height, .. } => {
            let safe_half_h = half_height.max(0.01);
            let safe_half_w = safe_half_h * aspect;
            glam::camera::rh::proj::directx::orthographic(
                -safe_half_w,
                safe_half_w,
                -safe_half_h,
                safe_half_h,
                split_near,
                split_far,
            )
        }
    };

    let inv_vp = (slice_proj * cam_view).inverse();
    let mut corners = [Vec3::ZERO; 8];
    let mut idx = 0_usize;
    for &z in &[0.0_f32, 1.0_f32] {
        for &y in &[-1.0_f32, 1.0_f32] {
            for &x in &[-1.0_f32, 1.0_f32] {
                let clip = inv_vp * Vec4::new(x, y, z, 1.0);
                let w = if clip.w.abs() > 1.0e-6 { clip.w } else { 1.0 };
                corners[idx] = clip.truncate() / w;
                idx += 1;
            }
        }
    }

    let center = corners.iter().copied().sum::<Vec3>() / 8.0;
    let radius = corners
        .iter()
        .map(|c| (*c - center).length())
        .fold(0.0_f32, f32::max);
    (center, radius)
}

#[cfg(test)]
mod tests {
    use super::{
        SHADOW_CASCADE_COUNT, SHADOW_MAP_RESOLUTION, compute_cascade_splits,
        compute_cascaded_shadow_matrices, stable_shadow_view,
    };
    use crate::camera::{CameraMode, CameraProjection, ViewportCamera};
    use glam::Vec3;

    #[test]
    fn cascade_splits_are_strictly_increasing_and_bounded() {
        let splits = compute_cascade_splits(0.1, 2500.0, 0.78);
        assert_eq!(splits.len(), SHADOW_CASCADE_COUNT);
        assert!(splits[0] > 0.1);
        assert!(splits[0] < splits[1]);
        assert!(splits[1] < splits[2]);
        assert!(splits[2] <= 140.0 + 1e-4);

        let short_splits = compute_cascade_splits(0.5, 45.0, 0.75);
        assert!(short_splits[0] > 0.5 && short_splits[0] < short_splits[1]);
        assert!(short_splits[1] < short_splits[2]);
        assert!((short_splits[2] - 45.0).abs() < 1e-4);
    }

    #[test]
    fn sub_texel_focus_motion_does_not_move_shadow_projection() {
        let light = Vec3::new(-0.4, -0.8, -0.35).normalize();
        let up = Vec3::Y;
        let a = stable_shadow_view(Vec3::ZERO, light, up, 14.0, SHADOW_MAP_RESOLUTION);
        let b = stable_shadow_view(
            Vec3::new(0.0001, 0.0, 0.0001),
            light,
            up,
            14.0,
            SHADOW_MAP_RESOLUTION,
        );
        let delta = (a - b)
            .to_cols_array()
            .into_iter()
            .map(f32::abs)
            .fold(0.0_f32, f32::max);
        assert!(
            delta < 1.0e-5,
            "sub-texel camera motion shifted light view by {delta}"
        );
    }

    #[test]
    fn large_focus_motion_shifts_shadow_uv_by_whole_texels() {
        let light = Vec3::new(-0.4, -0.8, -0.35).normalize();
        let up = Vec3::Y;
        let proj =
            glam::camera::rh::proj::directx::orthographic(-14.0, 14.0, -14.0, 14.0, 0.5, 64.0);
        let vp_a = proj * stable_shadow_view(Vec3::ZERO, light, up, 14.0, SHADOW_MAP_RESOLUTION);
        let vp_b = proj
            * stable_shadow_view(
                Vec3::new(3.7, 0.0, -2.3),
                light,
                up,
                14.0,
                SHADOW_MAP_RESOLUTION,
            );

        let sample_world = Vec3::new(1.25, 0.5, -0.75);
        let ndc_a = vp_a.project_point3(sample_world);
        let ndc_b = vp_b.project_point3(sample_world);
        let uv_delta_x = (ndc_b.x - ndc_a.x) * 0.5 * (SHADOW_MAP_RESOLUTION as f32);
        let uv_delta_y = (ndc_b.y - ndc_a.y) * 0.5 * (SHADOW_MAP_RESOLUTION as f32);
        let frac_x = (uv_delta_x - uv_delta_x.round()).abs();
        let frac_y = (uv_delta_y - uv_delta_y.round()).abs();
        assert!(
            frac_x < 1.0e-3 && frac_y < 1.0e-3,
            "expected whole-texel shadow UV shift, got dx={uv_delta_x}, dy={uv_delta_y}"
        );
    }

    #[test]
    fn all_three_cascades_preserve_texel_snapping_and_rotation_invariant_extents() {
        let sun_dir = Vec3::new(-0.45, -0.82, -0.35).normalize();
        let aspect = 16.0 / 9.0;

        let cam_base = ViewportCamera {
            position: [0.0, 3.0, 8.0],
            yaw_deg: 0.0,
            pitch_deg: -15.0,
            orbit_target: [0.0, 0.0, 0.0],
            orbit_distance: 8.0,
            mode: CameraMode::FreeFly,
            projection: CameraProjection::default(),
        };
        let cam_subtexel = ViewportCamera {
            position: [0.0001, 3.0, 8.0001],
            ..cam_base.clone()
        };
        let cam_rotated = ViewportCamera {
            yaw_deg: 37.5,
            pitch_deg: -42.0,
            ..cam_base.clone()
        };
        let cam_moved = ViewportCamera {
            position: [4.7, 3.0, -3.1],
            ..cam_base.clone()
        };

        let csm_base =
            compute_cascaded_shadow_matrices(&cam_base, aspect, sun_dir, SHADOW_MAP_RESOLUTION);
        let csm_sub =
            compute_cascaded_shadow_matrices(&cam_subtexel, aspect, sun_dir, SHADOW_MAP_RESOLUTION);
        let csm_rot =
            compute_cascaded_shadow_matrices(&cam_rotated, aspect, sun_dir, SHADOW_MAP_RESOLUTION);
        let csm_moved =
            compute_cascaded_shadow_matrices(&cam_moved, aspect, sun_dir, SHADOW_MAP_RESOLUTION);

        let sample_world = Vec3::new(1.5, 0.25, -2.0);
        for k in 0..SHADOW_CASCADE_COUNT {
            // Sub-texel camera motion leaves every cascade's view-projection matrix invariant.
            let delta = (csm_base.cascades[k].light_view_proj
                - csm_sub.cascades[k].light_view_proj)
                .to_cols_array()
                .into_iter()
                .map(f32::abs)
                .fold(0.0_f32, f32::max);
            assert!(
                delta < 1.0e-5,
                "cascade {k} shifted under sub-texel motion by {delta}"
            );

            // Camera rotation does not change cascade half-extent (prevents texel size swimming).
            assert_eq!(
                csm_base.cascades[k].half_extent, csm_rot.cascades[k].half_extent,
                "cascade {k} extent changed under camera rotation"
            );

            // Large camera translation shifts shadow UVs by whole texels in every cascade.
            let ndc_a = csm_base.cascades[k]
                .light_view_proj
                .project_point3(sample_world);
            let ndc_b = csm_moved.cascades[k]
                .light_view_proj
                .project_point3(sample_world);
            let uv_dx = (ndc_b.x - ndc_a.x) * 0.5 * (SHADOW_MAP_RESOLUTION as f32);
            let uv_dy = (ndc_b.y - ndc_a.y) * 0.5 * (SHADOW_MAP_RESOLUTION as f32);
            let frac_x = (uv_dx - uv_dx.round()).abs();
            let frac_y = (uv_dy - uv_dy.round()).abs();
            assert!(
                frac_x < 5.0e-3 && frac_y < 5.0e-3,
                "cascade {k} UV shift not quantized to texels: dx={uv_dx}, dy={uv_dy}"
            );
        }
    }
}
