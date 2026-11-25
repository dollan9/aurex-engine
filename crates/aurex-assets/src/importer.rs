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

/// Magic header identifying versioned compact binary `MeshData` cache payloads.
pub const MESH_BINARY_MAGIC: &[u8; 4] = b"AMSH";
/// Magic header identifying versioned compact binary `TextureData` cache payloads.
pub const TEXTURE_BINARY_MAGIC: &[u8; 4] = b"ATEX";
/// Current format version for compact binary mesh and texture cache payloads.
pub const BINARY_ASSET_FORMAT_VERSION: u32 = 1;

const SHA256_LEN: usize = 32;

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
    let raw = serde_json::to_vec(value)?;
    compress_raw_and_write_zstd(&raw, dest)
}

pub fn read_and_decompress_zstd<T: DeserializeOwned>(src: &Path) -> EngineResult<T> {
    let raw = read_and_decompress_raw_zstd(src)?;
    let parsed = serde_json::from_slice(&raw)?;
    Ok(parsed)
}

fn compress_raw_and_write_zstd(raw: &[u8], dest: &Path) -> EngineResult<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let compressed = zstd::stream::encode_all(raw, ZSTD_COMPRESSION_LEVEL).map_err(|e| {
        EngineError::new(
            ErrorCode::IoFailure,
            format!("Zstd compression failed for '{}': {e}", dest.display()),
        )
    })?;
    fs::write(dest, compressed)?;
    Ok(())
}

fn read_and_decompress_raw_zstd(src: &Path) -> EngineResult<Vec<u8>> {
    let compressed = fs::read(src)?;
    zstd::stream::decode_all(&compressed[..]).map_err(|e| {
        EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Zstd decompression failed for '{}': {e}", src.display()),
        )
    })
}

fn is_legacy_json_object(raw: &[u8]) -> bool {
    raw.iter()
        .find(|b| !b.is_ascii_whitespace())
        .is_some_and(|&b| b == b'{')
}

fn checked_u32_len(len: usize, label: &str) -> EngineResult<u32> {
    u32::try_from(len).map_err(|_| {
        EngineError::new(
            ErrorCode::SerializationFailure,
            format!("{label} length {len} exceeds u32"),
        )
    })
}

fn push_string_binary(buf: &mut Vec<u8>, s: &str, label: &str) -> EngineResult<()> {
    let len = checked_u32_len(s.len(), label)?;
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
    Ok(())
}

fn append_sha256_trailer(buf: &mut Vec<u8>) {
    let digest = Sha256::digest(&buf[..]);
    buf.extend_from_slice(&digest);
}

fn verify_and_strip_sha256_trailer<'a>(raw: &'a [u8], label: &str) -> EngineResult<&'a [u8]> {
    if raw.len() < 8 + SHA256_LEN {
        return Err(EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Truncated binary {label} payload ({} bytes)", raw.len()),
        ));
    }
    let body_len = raw.len() - SHA256_LEN;
    let Some((body, expected_digest)) = raw.split_at_checked(body_len) else {
        return Err(EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Invalid binary {label} payload length"),
        ));
    };
    let actual_digest = Sha256::digest(body);
    if &actual_digest[..] != expected_digest {
        return Err(EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Binary {label} payload SHA-256 checksum mismatch"),
        ));
    }
    Ok(body)
}

struct BinaryCursor<'a> {
    remaining: &'a [u8],
}

impl<'a> BinaryCursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { remaining: bytes }
    }

    fn read_bytes(&mut self, len: usize, label: &str) -> EngineResult<&'a [u8]> {
        let Some((head, tail)) = self.remaining.split_at_checked(len) else {
            return Err(EngineError::new(
                ErrorCode::SerializationFailure,
                format!(
                    "Unexpected EOF reading {label}: needed {len} bytes, {} remaining",
                    self.remaining.len()
                ),
            ));
        };
        self.remaining = tail;
        Ok(head)
    }

    fn read_u8(&mut self, label: &str) -> EngineResult<u8> {
        let bytes = self.read_bytes(1, label)?;
        Ok(bytes[0])
    }

    fn read_u32(&mut self, label: &str) -> EngineResult<u32> {
        let bytes = self.read_bytes(4, label)?;
        let arr: [u8; 4] = bytes.try_into().map_err(|_| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                format!("Failed to decode u32 for {label}"),
            )
        })?;
        Ok(u32::from_le_bytes(arr))
    }

    fn read_u64(&mut self, label: &str) -> EngineResult<u64> {
        let bytes = self.read_bytes(8, label)?;
        let arr: [u8; 8] = bytes.try_into().map_err(|_| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                format!("Failed to decode u64 for {label}"),
            )
        })?;
        Ok(u64::from_le_bytes(arr))
    }

    fn read_f32(&mut self, label: &str) -> EngineResult<f32> {
        let bytes = self.read_bytes(4, label)?;
        let arr: [u8; 4] = bytes.try_into().map_err(|_| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                format!("Failed to decode f32 for {label}"),
            )
        })?;
        Ok(f32::from_le_bytes(arr))
    }

    fn read_vec3(&mut self, label: &str) -> EngineResult<[f32; 3]> {
        Ok([
            self.read_f32(label)?,
            self.read_f32(label)?,
            self.read_f32(label)?,
        ])
    }

    fn read_vec2(&mut self, label: &str) -> EngineResult<[f32; 2]> {
        Ok([self.read_f32(label)?, self.read_f32(label)?])
    }

    fn read_string(&mut self, label: &str) -> EngineResult<String> {
        let len_u32 = self.read_u32(label)?;
        let len = usize::try_from(len_u32).map_err(|_| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                format!("{label} string length exceeds usize"),
            )
        })?;
        let bytes = self.read_bytes(len, label)?;
        let text = std::str::from_utf8(bytes).map_err(|e| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                format!("Invalid UTF-8 in {label}: {e}"),
            )
        })?;
        Ok(text.to_owned())
    }

    fn read_vec_checked<T>(
        &mut self,
        elem_min_bytes: usize,
        label: &str,
        mut read_elem: impl FnMut(&mut Self) -> EngineResult<T>,
    ) -> EngineResult<Vec<T>> {
        let count_u32 = self.read_u32(label)?;
        let count = usize::try_from(count_u32).map_err(|_| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                format!("{label} count exceeds usize"),
            )
        })?;
        let min_required = count.checked_mul(elem_min_bytes).ok_or_else(|| {
            EngineError::new(
                ErrorCode::SerializationFailure,
                format!("{label} byte length overflow"),
            )
        })?;
        if min_required > self.remaining.len() {
            return Err(EngineError::new(
                ErrorCode::SerializationFailure,
                format!(
                    "Truncated {label} array: declared {count} items ({min_required} min bytes), {} remaining",
                    self.remaining.len()
                ),
            ));
        }
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            out.push(read_elem(self)?);
        }
        Ok(out)
    }

    fn ensure_exhausted(&self, label: &str) -> EngineResult<()> {
        if !self.remaining.is_empty() {
            return Err(EngineError::new(
                ErrorCode::SerializationFailure,
                format!(
                    "Unexpected trailing {} bytes in binary {label} payload",
                    self.remaining.len()
                ),
            ));
        }
        Ok(())
    }
}

/// Encode `MeshData` into the deterministic, versioned compact binary format (`AMSH` v1)
/// with a 32-byte SHA-256 integrity trailer.
pub fn encode_mesh_binary(mesh: &MeshData) -> EngineResult<Vec<u8>> {
    let pos_len = checked_u32_len(mesh.positions.len(), "mesh positions")?;
    let norm_len = checked_u32_len(mesh.normals.len(), "mesh normals")?;
    let uv_len = checked_u32_len(mesh.uvs.len(), "mesh uvs")?;
    let idx_len = checked_u32_len(mesh.indices.len(), "mesh indices")?;
    let submesh_len = checked_u32_len(mesh.submesh_names.len(), "mesh submesh_names")?;
    let bone_len = checked_u32_len(mesh.bone_names.len(), "mesh bone_names")?;

    let strings_bytes: usize = mesh
        .submesh_names
        .iter()
        .chain(mesh.bone_names.iter())
        .map(|s| 4usize.saturating_add(s.len()))
        .sum();
    let approx_capacity = 4
        + 4
        + 1
        + 24
        + 24
        + mesh.positions.len().saturating_mul(12)
        + mesh.normals.len().saturating_mul(12)
        + mesh.uvs.len().saturating_mul(8)
        + mesh.indices.len().saturating_mul(4)
        + strings_bytes
        + SHA256_LEN;

    let mut buf = Vec::with_capacity(approx_capacity);
    buf.extend_from_slice(MESH_BINARY_MAGIC);
    buf.extend_from_slice(&BINARY_ASSET_FORMAT_VERSION.to_le_bytes());
    buf.push(u8::from(mesh.has_skeleton));

    for c in mesh.bounding_min {
        buf.extend_from_slice(&c.to_le_bytes());
    }
    for c in mesh.bounding_max {
        buf.extend_from_slice(&c.to_le_bytes());
    }

    buf.extend_from_slice(&pos_len.to_le_bytes());
    for p in &mesh.positions {
        for c in p {
            buf.extend_from_slice(&c.to_le_bytes());
        }
    }

    buf.extend_from_slice(&norm_len.to_le_bytes());
    for n in &mesh.normals {
        for c in n {
            buf.extend_from_slice(&c.to_le_bytes());
        }
    }

    buf.extend_from_slice(&uv_len.to_le_bytes());
    for uv in &mesh.uvs {
        for c in uv {
            buf.extend_from_slice(&c.to_le_bytes());
        }
    }

    buf.extend_from_slice(&idx_len.to_le_bytes());
    for &idx in &mesh.indices {
        buf.extend_from_slice(&idx.to_le_bytes());
    }

    buf.extend_from_slice(&submesh_len.to_le_bytes());
    for name in &mesh.submesh_names {
        push_string_binary(&mut buf, name, "submesh_name")?;
    }

    buf.extend_from_slice(&bone_len.to_le_bytes());
    for name in &mesh.bone_names {
        push_string_binary(&mut buf, name, "bone_name")?;
    }

    append_sha256_trailer(&mut buf);
    Ok(buf)
}

/// Decode `MeshData` from the versioned compact binary format (`AMSH` v1).
pub fn decode_mesh_binary(raw: &[u8]) -> EngineResult<MeshData> {
    let body = verify_and_strip_sha256_trailer(raw, "mesh")?;
    let mut cursor = BinaryCursor::new(body);

    let magic = cursor.read_bytes(4, "mesh magic")?;
    if magic != MESH_BINARY_MAGIC {
        return Err(EngineError::new(
            ErrorCode::SerializationFailure,
            "Invalid binary mesh magic header",
        ));
    }

    let version = cursor.read_u32("mesh version")?;
    if version != BINARY_ASSET_FORMAT_VERSION {
        return Err(EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Unsupported binary mesh format version {version}"),
        ));
    }

    let flags = cursor.read_u8("mesh flags")?;
    if flags & !1 != 0 {
        return Err(EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Unsupported binary mesh flags 0x{flags:02x}"),
        ));
    }
    let has_skeleton = (flags & 1) != 0;

    let bounding_min = cursor.read_vec3("mesh bounding_min")?;
    let bounding_max = cursor.read_vec3("mesh bounding_max")?;
    let positions = cursor.read_vec_checked(12, "mesh positions", |c| c.read_vec3("position"))?;
    let normals = cursor.read_vec_checked(12, "mesh normals", |c| c.read_vec3("normal"))?;
    let uvs = cursor.read_vec_checked(8, "mesh uvs", |c| c.read_vec2("uv"))?;
    let indices = cursor.read_vec_checked(4, "mesh indices", |c| c.read_u32("index"))?;
    let submesh_names =
        cursor.read_vec_checked(4, "mesh submesh_names", |c| c.read_string("submesh_name"))?;
    let bone_names =
        cursor.read_vec_checked(4, "mesh bone_names", |c| c.read_string("bone_name"))?;

    cursor.ensure_exhausted("mesh")?;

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

/// Encode `TextureData` into the deterministic, versioned compact binary format (`ATEX` v1)
/// with a 32-byte SHA-256 integrity trailer.
pub fn encode_texture_binary(tex: &TextureData) -> EngineResult<Vec<u8>> {
    let rgba_len = u64::try_from(tex.rgba8.len()).map_err(|_| {
        EngineError::new(
            ErrorCode::SerializationFailure,
            "Texture byte length exceeds u64",
        )
    })?;

    let mut buf = Vec::with_capacity(
        24usize
            .saturating_add(tex.rgba8.len())
            .saturating_add(SHA256_LEN),
    );
    buf.extend_from_slice(TEXTURE_BINARY_MAGIC);
    buf.extend_from_slice(&BINARY_ASSET_FORMAT_VERSION.to_le_bytes());
    buf.extend_from_slice(&tex.width.to_le_bytes());
    buf.extend_from_slice(&tex.height.to_le_bytes());
    buf.extend_from_slice(&rgba_len.to_le_bytes());
    buf.extend_from_slice(&tex.rgba8);
    append_sha256_trailer(&mut buf);
    Ok(buf)
}

/// Decode `TextureData` from the versioned compact binary format (`ATEX` v1).
pub fn decode_texture_binary(raw: &[u8]) -> EngineResult<TextureData> {
    let body = verify_and_strip_sha256_trailer(raw, "texture")?;
    let mut cursor = BinaryCursor::new(body);

    let magic = cursor.read_bytes(4, "texture magic")?;
    if magic != TEXTURE_BINARY_MAGIC {
        return Err(EngineError::new(
            ErrorCode::SerializationFailure,
            "Invalid binary texture magic header",
        ));
    }

    let version = cursor.read_u32("texture version")?;
    if version != BINARY_ASSET_FORMAT_VERSION {
        return Err(EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Unsupported binary texture format version {version}"),
        ));
    }

    let width = cursor.read_u32("texture width")?;
    let height = cursor.read_u32("texture height")?;
    let rgba_len_u64 = cursor.read_u64("texture rgba8_len")?;
    let rgba_len = usize::try_from(rgba_len_u64).map_err(|_| {
        EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Texture rgba8 length {rgba_len_u64} exceeds usize"),
        )
    })?;
    let rgba8 = cursor.read_bytes(rgba_len, "texture rgba8")?.to_vec();
    cursor.ensure_exhausted("texture")?;

    Ok(TextureData {
        width,
        height,
        rgba8,
    })
}

/// Encode `MeshData` using the compact binary format (`AMSH` v1) and write Zstd-compressed bytes.
pub fn write_cached_mesh_zstd(mesh: &MeshData, dest: &Path) -> EngineResult<()> {
    let encoded = encode_mesh_binary(mesh)?;
    compress_raw_and_write_zstd(&encoded, dest)
}

/// Read a Zstd-compressed cached `MeshData`, supporting `AMSH` binary v1 and legacy JSON payloads.
pub fn read_cached_mesh_zstd(src: &Path) -> EngineResult<MeshData> {
    let raw = read_and_decompress_raw_zstd(src)?;
    if raw.starts_with(MESH_BINARY_MAGIC) {
        decode_mesh_binary(&raw)
    } else if is_legacy_json_object(&raw) {
        let parsed = serde_json::from_slice(&raw)?;
        Ok(parsed)
    } else {
        Err(EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Unrecognized cached mesh payload in '{}'", src.display()),
        ))
    }
}

/// Encode `TextureData` using the compact binary format (`ATEX` v1) and write Zstd-compressed bytes.
pub fn write_cached_texture_zstd(tex: &TextureData, dest: &Path) -> EngineResult<()> {
    let encoded = encode_texture_binary(tex)?;
    compress_raw_and_write_zstd(&encoded, dest)
}

/// Read a Zstd-compressed cached `TextureData`, supporting `ATEX` binary v1 and legacy JSON payloads.
pub fn read_cached_texture_zstd(src: &Path) -> EngineResult<TextureData> {
    let raw = read_and_decompress_raw_zstd(src)?;
    if raw.starts_with(TEXTURE_BINARY_MAGIC) {
        decode_texture_binary(&raw)
    } else if is_legacy_json_object(&raw) {
        let parsed = serde_json::from_slice(&raw)?;
        Ok(parsed)
    } else {
        Err(EngineError::new(
            ErrorCode::SerializationFailure,
            format!("Unrecognized cached texture payload in '{}'", src.display()),
        ))
    }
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
