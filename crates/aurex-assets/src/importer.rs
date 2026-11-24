#![forbid(unsafe_code)]

use crate::types::{AssetKind, AssetMetadata, MeshData, TextureData};
use aurex_core::{EngineError, EngineResult, ErrorCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const ZSTD_COMPRESSION_LEVEL: i32 = 3;

#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[must_use]
pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[must_use]
pub fn compute_bounds(positions: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let Some(&first) = positions.first() else {
        return ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
    };
    let mut min = first;
    let mut max = first;
    for &p in positions.iter().skip(1) {
        min[0] = min[0].min(p[0]);
        min[1] = min[1].min(p[1]);
        min[2] = min[2].min(p[2]);
        max[0] = max[0].max(p[0]);
        max[1] = max[1].max(p[1]);
        max[2] = max[2].max(p[2]);
    }
    (min, max)
}

pub fn classify_extension(ext: &str) -> AssetKind {
    match ext {
        "gltf" | "glb" | "obj" | "blend" | "fbx" => AssetKind::Mesh,
        "png" | "jpg" | "jpeg" | "webp" | "tga" | "hdr" => AssetKind::Texture,
        "wav" | "ogg" | "flac" | "mp3" => AssetKind::Audio,
        "mat" | "material" => AssetKind::Material,
        "skel" | "skeleton" => AssetKind::Skeleton,
        "anim" => AssetKind::Animation,
        "prefab" => AssetKind::Prefab,
        _ => AssetKind::Unknown,
    }
}

pub fn parse_gltf_to_mesh_data(path: &Path) -> EngineResult<MeshData> {
    let (document, buffers, _images) = gltf::import(path).map_err(|e| {
        EngineError::new(
            ErrorCode::ValidationFailed,
            format!("Failed to import glTF/GLB '{}': {e}", path.display()),
        )
    })?;

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut submesh_names: Vec<String> = Vec::new();

    for mesh in document.meshes() {
        let mesh_name = mesh
            .name()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("mesh_{}", mesh.index()));
        submesh_names.push(mesh_name);

        for primitive in mesh.primitives() {
            let reader = primitive.reader(|buffer| buffers.get(buffer.index()).map(|b| &b.0[..]));
            let base_vertex = u32::try_from(positions.len()).map_err(|_| {
                EngineError::new(ErrorCode::ValidationFailed, "Mesh vertex count exceeds u32")
            })?;

            let mut added_vertices = 0u32;
            if let Some(pos_iter) = reader.read_positions() {
                for p in pos_iter {
                    positions.push(p);
                    added_vertices = added_vertices.saturating_add(1);
                }
            }

            if added_vertices == 0 {
                continue;
            }

            let added_usize = usize::try_from(added_vertices).map_err(|_| {
                EngineError::new(ErrorCode::ValidationFailed, "Mesh vertex count overflow")
            })?;

            if let Some(norm_iter) = reader.read_normals() {
                let mut count = 0usize;
                for n in norm_iter {
                    normals.push(n);
                    count += 1;
                }
                while count < added_usize {
                    normals.push([0.0, 1.0, 0.0]);
                    count += 1;
                }
            } else {
                normals.extend(std::iter::repeat_n([0.0, 1.0, 0.0], added_usize));
            }

            if let Some(uv_reader) = reader.read_tex_coords(0) {
                let mut count = 0usize;
                for uv in uv_reader.into_f32() {
                    uvs.push(uv);
                    count += 1;
                }
                while count < added_usize {
                    uvs.push([0.0, 0.0]);
                    count += 1;
                }
            } else {
                uvs.extend(std::iter::repeat_n([0.0, 0.0], added_usize));
            }

            if let Some(idx_reader) = reader.read_indices() {
                for idx in idx_reader.into_u32() {
                    let offset_idx = base_vertex.checked_add(idx).ok_or_else(|| {
                        EngineError::new(ErrorCode::ValidationFailed, "Mesh index overflow")
                    })?;
                    indices.push(offset_idx);
                }
            } else {
                for local_idx in 0..added_vertices {
                    indices.push(base_vertex.saturating_add(local_idx));
                }
            }
        }
    }

    let mut has_skeleton = false;
    let mut bone_names: Vec<String> = Vec::new();
    for skin in document.skins() {
        has_skeleton = true;
        for joint in skin.joints() {
            let joint_name = joint
                .name()
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("joint_{}", joint.index()));
            bone_names.push(joint_name);
        }
    }

    let (bounding_min, bounding_max) = compute_bounds(&positions);
    Ok(MeshData {
        positions,
        normals,
        uvs,
        indices,
        submesh_names,
        has_skeleton,
        bone_names,
        bounding_min,
        bounding_max,
    })
}

pub fn parse_obj_to_mesh_data(path: &Path) -> EngineResult<MeshData> {
    let (models, materials_result) =
        tobj::load_obj(path, &tobj::GPU_LOAD_OPTIONS).map_err(|e| {
            EngineError::new(
                ErrorCode::ValidationFailed,
                format!("Failed to load OBJ '{}': {e}", path.display()),
            )
        })?;

    if let Err(err) = materials_result {
        tracing::debug!(
            "OBJ '{}' loaded without external MTL ({err})",
            path.display()
        );
    }

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut submesh_names: Vec<String> = Vec::new();

    for model in models {
        submesh_names.push(model.name);
        let mesh = model.mesh;
        let base_vertex = u32::try_from(positions.len()).map_err(|_| {
            EngineError::new(ErrorCode::ValidationFailed, "OBJ vertex count exceeds u32")
        })?;

        let vertex_count = mesh.positions.len() / 3;
        for &chunk in mesh.positions.as_chunks::<3>().0 {
            positions.push(chunk);
        }

        let mut norm_count = 0usize;
        for &chunk in mesh.normals.as_chunks::<3>().0 {
            if norm_count >= vertex_count {
                break;
            }
            normals.push(chunk);
            norm_count += 1;
        }
        while norm_count < vertex_count {
            normals.push([0.0, 1.0, 0.0]);
            norm_count += 1;
        }

        let mut uv_count = 0usize;
        for &chunk in mesh.texcoords.as_chunks::<2>().0 {
            if uv_count >= vertex_count {
                break;
            }
            uvs.push(chunk);
            uv_count += 1;
        }
        while uv_count < vertex_count {
            uvs.push([0.0, 0.0]);
            uv_count += 1;
        }

        for idx in mesh.indices {
            let offset_idx = base_vertex.checked_add(idx).ok_or_else(|| {
                EngineError::new(ErrorCode::ValidationFailed, "OBJ index overflow")
            })?;
            indices.push(offset_idx);
        }
    }

    let (bounding_min, bounding_max) = compute_bounds(&positions);
    Ok(MeshData {
        positions,
        normals,
        uvs,
        indices,
        submesh_names,
        has_skeleton: false,
        bone_names: Vec::new(),
        bounding_min,
        bounding_max,
    })
}

pub fn parse_image_to_texture_data(path: &Path) -> EngineResult<TextureData> {
    let img = image::open(path).map_err(|e| {
        EngineError::new(
            ErrorCode::ValidationFailed,
            format!("Failed to decode image '{}': {e}", path.display()),
        )
    })?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(TextureData {
        width,
        height,
        rgba8: rgba.into_raw(),
    })
}

pub fn validate_audio_bytes(ext: &str, bytes: &[u8]) -> EngineResult<()> {
    if bytes.is_empty() {
        return Err(EngineError::new(
            ErrorCode::ValidationFailed,
            "Audio file is empty",
        ));
    }

    let valid = match ext {
        "wav" => bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE",
        "ogg" => bytes.len() >= 4 && &bytes[0..4] == b"OggS",
        "flac" => bytes.len() >= 4 && &bytes[0..4] == b"fLaC",
        "mp3" => {
            (bytes.len() >= 3 && &bytes[0..3] == b"ID3")
                || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
        }
        _ => false,
    };

    if !valid {
        return Err(EngineError::new(
            ErrorCode::ValidationFailed,
            format!("Invalid or unrecognized .{ext} audio header"),
        ));
    }

    Ok(())
}

pub fn convert_via_blender(source: &Path, ext: &str, output_glb: &Path) -> EngineResult<()> {
    if let Some(parent) = output_glb.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut cmd = Command::new("blender");
    cmd.arg("--background");

    let py_expr = match ext {
        "blend" => {
            cmd.arg(source);
            "import os, bpy; bpy.ops.export_scene.gltf(filepath=os.environ['AUREX_BLENDER_OUT'], export_format='GLB')"
        }
        "fbx" => {
            "import os, bpy; bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.fbx(filepath=os.environ['AUREX_BLENDER_SRC']); bpy.ops.export_scene.gltf(filepath=os.environ['AUREX_BLENDER_OUT'], export_format='GLB')"
        }
        _ => {
            return Err(EngineError::new(
                ErrorCode::UnsupportedOperation,
                format!("Unsupported Blender conversion extension '.{ext}'"),
            ));
        }
    };

    cmd.arg("--python-expr")
        .arg(py_expr)
        .env("AUREX_BLENDER_SRC", source)
        .env("AUREX_BLENDER_OUT", output_glb);

    let output = cmd.output().map_err(|e| {
        EngineError::new(
            ErrorCode::UnsupportedOperation,
            format!(
                "Cannot import '.{ext}' asset '{}': `blender` CLI is required for .{ext} conversion to GLB but could not be executed ({e}). Install Blender on PATH or export to .glb/.gltf.",
                source.display()
            ),
        )
    })?;

    if !output.status.success() || !output_glb.exists() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(EngineError::new(
            ErrorCode::UnsupportedOperation,
            format!(
                "Blender failed while converting '.{ext}' asset '{}' (status {}): {}",
                source.display(),
                output.status,
                stderr.trim()
            ),
        ));
    }

    Ok(())
}

pub fn compress_and_write_zstd<T: Serialize>(value: &T, dest: &Path) -> EngineResult<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let raw = serde_json::to_vec(value)?;
    let compressed = zstd::stream::encode_all(&raw[..], ZSTD_COMPRESSION_LEVEL).map_err(|e| {
        EngineError::new(
            ErrorCode::IoFailure,
            format!("Zstd compression failed for '{}': {e}", dest.display()),
        )
    })?;
    fs::write(dest, compressed)?;
    Ok(())
}

pub fn read_and_decompress_zstd<T: DeserializeOwned>(src: &Path) -> EngineResult<T> {
    let compressed = fs::read(src)?;
    let raw = zstd::stream::decode_all(&compressed[..]).map_err(|e| {
        EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Zstd decompression failed for '{}': {e}", src.display()),
        )
    })?;
    let parsed = serde_json::from_slice(&raw)?;
    Ok(parsed)
}

pub fn write_meta_sidecar(meta_path: &Path, meta: &AssetMetadata) -> EngineResult<()> {
    if let Some(parent) = meta_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let ron_str =
        ron::ser::to_string_pretty(meta, ron::ser::PrettyConfig::default()).map_err(|e| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                format!(
                    "Failed to serialize RON metadata '{}': {e}",
                    meta_path.display()
                ),
            )
        })?;
    fs::write(meta_path, ron_str)?;
    Ok(())
}

pub fn read_meta_sidecar(meta_path: &Path) -> EngineResult<AssetMetadata> {
    let text = fs::read_to_string(meta_path)?;
    ron::de::from_str(&text).map_err(|e| {
        EngineError::new(
            ErrorCode::SerializationFailure,
            format!(
                "Failed to parse RON metadata '{}': {e}",
                meta_path.display()
            ),
        )
    })
}
