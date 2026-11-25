#![forbid(unsafe_code)]

use crate::importer::{
    classify_extension, convert_via_blender, current_unix_secs, parse_gltf_to_mesh_data,
    parse_image_to_texture_data, parse_obj_to_mesh_data, read_cached_mesh_zstd,
    read_cached_texture_zstd, read_meta_sidecar, sha256_hex, validate_audio_bytes,
    write_cached_mesh_zstd, write_cached_texture_zstd, write_meta_sidecar,
};
use crate::types::{AssetKind, AssetMetadata, MeshData, TextureData};
use aurex_core::{AssetId, EngineError, EngineResult, ErrorCode};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const ASSET_DB_REL_PATH: &str = ".aurex_cache/asset_db.ron";

/// Persistent project asset registry backed by `.meta.ron` sidecars and `.aurex_cache/` compressed payloads.
#[derive(Debug, Clone, Default)]
pub struct AssetDatabase {
    project_root: Option<PathBuf>,
    assets: BTreeMap<AssetId, AssetMetadata>,
    sha256_index: BTreeMap<String, AssetId>,
}

impl AssetDatabase {
    /// Load an existing project asset database or initialize directories for a new project.
    pub fn load_or_init(project_root: &Path) -> EngineResult<Self> {
        ensure_asset_directories(project_root)?;

        let mut db = Self {
            project_root: Some(project_root.to_path_buf()),
            assets: BTreeMap::new(),
            sha256_index: BTreeMap::new(),
        };

        let index_path = project_root.join(ASSET_DB_REL_PATH);
        if index_path.exists() {
            let text = fs::read_to_string(&index_path)?;
            let records: Vec<AssetMetadata> = ron::de::from_str(&text).map_err(|e| {
                EngineError::new(
                    ErrorCode::SerializationFailure,
                    format!(
                        "Failed to parse asset index '{}': {e}",
                        index_path.display()
                    ),
                )
            })?;
            for meta in records {
                db.insert_record(meta);
            }
        }

        // Also scan `.meta.ron` sidecars under `assets/` so manual or external sidecar additions are discovered.
        let assets_dir = project_root.join("assets");
        if assets_dir.exists() {
            db.scan_sidecars_recursive(&assets_dir)?;
        }

        Ok(db)
    }

    /// Persist only the `.aurex_cache/asset_db.ron` index without rewriting unrelated `.meta.ron` sidecars.
    pub fn save_index(&self) -> EngineResult<()> {
        let project_root = self.require_project_root()?;
        ensure_asset_directories(project_root)?;

        let records: Vec<&AssetMetadata> = self.assets.values().collect();
        let ron_str = ron::ser::to_string_pretty(&records, ron::ser::PrettyConfig::default())
            .map_err(|e| {
                EngineError::new(
                    ErrorCode::SerializationFailure,
                    format!("Failed to serialize asset index: {e}"),
                )
            })?;
        fs::write(project_root.join(ASSET_DB_REL_PATH), ron_str)?;
        Ok(())
    }

    /// Persist the asset database index and all `.meta.ron` sidecar files to disk.
    pub fn save(&self) -> EngineResult<()> {
        let project_root = self.require_project_root()?;
        self.save_index()?;

        for meta in self.assets.values() {
            let sidecar_path = sidecar_path_for(project_root, &meta.relative_path);
            write_meta_sidecar(&sidecar_path, meta)?;
        }

        Ok(())
    }

    /// Import an external or project-local source file into the asset database.
    /// Identical SHA-256 contents are deduplicated to the existing asset record.
    pub fn import_file(
        &mut self,
        project_root: &Path,
        source: &Path,
        tags: Vec<String>,
    ) -> EngineResult<AssetMetadata> {
        if !source.exists() || !source.is_file() {
            return Err(EngineError::not_found(format!(
                "Source asset file does not exist: {}",
                source.display()
            )));
        }

        ensure_asset_directories(project_root)?;
        self.project_root = Some(project_root.to_path_buf());

        let ext = extract_extension(source)?;
        let kind = classify_extension(&ext);
        if kind == AssetKind::Unknown {
            return Err(EngineError::new(
                ErrorCode::UnsupportedOperation,
                format!("Unsupported asset file extension '.{ext}'"),
            ));
        }

        let source_bytes = fs::read(source)?;
        let sha256 = sha256_hex(&source_bytes);
        let byte_size = u64::try_from(source_bytes.len()).map_err(|_| {
            EngineError::new(ErrorCode::ValidationFailed, "Asset file size exceeds u64")
        })?;

        // SHA-256 deduplication: return existing metadata if content already exists on disk.
        if let Some(&existing_id) = self.sha256_index.get(&sha256)
            && let Some(existing) = self.assets.get_mut(&existing_id)
            && project_root.join(&existing.relative_path).exists()
        {
            let mut tags_changed = false;
            for tag in tags {
                if !existing.tags.contains(&tag) {
                    existing.tags.push(tag);
                    tags_changed = true;
                }
            }
            let updated = existing.clone();
            let sidecar_path = sidecar_path_for(project_root, &updated.relative_path);
            if tags_changed || !sidecar_path.exists() {
                write_meta_sidecar(&sidecar_path, &updated)?;
                self.save_index()?;
            }
            return Ok(updated);
        }

        let relative_path = allocate_relative_path(project_root, source, kind, &sha256)?;
        let dest_abs = project_root.join(&relative_path);
        let asset_id = AssetId::from_relative_path(&relative_path);

        let compressed_cache_path = process_and_cache_asset(
            project_root,
            source,
            &dest_abs,
            &ext,
            &source_bytes,
            asset_id,
        )?;

        // Copy source bytes to managed project assets directory if not already the exact file.
        if !paths_refer_to_same_file(source, &dest_abs) {
            if let Some(parent) = dest_abs.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&dest_abs, &source_bytes)?;
        }

        let name = source
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("asset")
            .to_string();

        let mut dedup_tags = Vec::new();
        for tag in tags {
            if !dedup_tags.contains(&tag) {
                dedup_tags.push(tag);
            }
        }

        let meta = AssetMetadata {
            id: asset_id,
            name,
            relative_path,
            kind,
            sha256,
            byte_size,
            tags: dedup_tags,
            dependencies: Vec::new(),
            imported_unix_secs: current_unix_secs(),
            compressed_cache_path,
        };

        self.insert_record(meta.clone());
        let sidecar_path = sidecar_path_for(project_root, &meta.relative_path);
        write_meta_sidecar(&sidecar_path, &meta)?;
        self.save_index()?;
        Ok(meta)
    }

    /// Re-run import parsing and cache generation for an existing asset from its stored file on disk.
    pub fn reimport(
        &mut self,
        project_root: &Path,
        asset_id: AssetId,
    ) -> EngineResult<AssetMetadata> {
        self.project_root = Some(project_root.to_path_buf());
        let existing = self
            .assets
            .get(&asset_id)
            .cloned()
            .ok_or_else(|| EngineError::not_found(format!("Asset {asset_id} not found")))?;

        let source_path = project_root.join(&existing.relative_path);
        if !source_path.exists() || !source_path.is_file() {
            return Err(EngineError::not_found(format!(
                "Stored asset file missing at '{}'",
                source_path.display()
            )));
        }

        let ext = extract_extension(&source_path)?;
        let bytes = fs::read(&source_path)?;
        let new_sha256 = sha256_hex(&bytes);
        let new_size = u64::try_from(bytes.len()).map_err(|_| {
            EngineError::new(ErrorCode::ValidationFailed, "Asset file size exceeds u64")
        })?;

        let compressed_cache_path = process_and_cache_asset(
            project_root,
            &source_path,
            &source_path,
            &ext,
            &bytes,
            asset_id,
        )?;

        if existing.sha256 != new_sha256 {
            self.sha256_index.remove(&existing.sha256);
        }

        let mut updated = existing;
        updated.sha256 = new_sha256;
        updated.byte_size = new_size;
        updated.imported_unix_secs = current_unix_secs();
        updated.compressed_cache_path = compressed_cache_path;

        self.insert_record(updated.clone());
        let sidecar_path = sidecar_path_for(project_root, &updated.relative_path);
        write_meta_sidecar(&sidecar_path, &updated)?;
        self.save_index()?;
        Ok(updated)
    }

    #[must_use]
    pub fn find_by_id(&self, asset_id: AssetId) -> Option<&AssetMetadata> {
        self.assets.get(&asset_id)
    }

    #[must_use]
    pub fn find_by_tag(&self, tag: &str) -> Vec<&AssetMetadata> {
        self.assets
            .values()
            .filter(|meta| meta.tags.iter().any(|t| t == tag))
            .collect()
    }

    #[must_use]
    pub fn list_all(&self) -> Vec<&AssetMetadata> {
        self.assets.values().collect()
    }

    /// Load CPU `MeshData` from the compressed `.aurex_cache/` payload or fall back to parsing the source asset.
    pub fn load_mesh_data(&self, asset_id: AssetId) -> EngineResult<MeshData> {
        let project_root = self.require_project_root()?;
        self.load_mesh_data_at(project_root, asset_id)
    }

    /// Load CPU `MeshData` using an explicit project root path.
    pub fn load_mesh_data_at(
        &self,
        project_root: &Path,
        asset_id: AssetId,
    ) -> EngineResult<MeshData> {
        let meta = self
            .assets
            .get(&asset_id)
            .ok_or_else(|| EngineError::not_found(format!("Mesh asset {asset_id} not found")))?;
        if meta.kind != AssetKind::Mesh {
            return Err(EngineError::validation(format!(
                "Asset {asset_id} is {:?}, expected Mesh",
                meta.kind
            )));
        }

        if let Some(cache_rel) = &meta.compressed_cache_path {
            let cache_abs = project_root.join(cache_rel);
            if cache_abs.exists() {
                return read_cached_mesh_zstd(&cache_abs);
            }
        }

        let source_abs = project_root.join(&meta.relative_path);
        let ext = extract_extension(&source_abs)?;
        match ext.as_str() {
            "gltf" | "glb" => parse_gltf_to_mesh_data(&source_abs),
            "obj" => parse_obj_to_mesh_data(&source_abs),
            _ => Err(EngineError::new(
                ErrorCode::UnsupportedOperation,
                format!("No direct mesh decoder for '.{ext}' without cached .mesh.zst"),
            )),
        }
    }

    /// Load decoded RGBA8 `TextureData` from compressed cache or source image file.
    pub fn load_texture_data(&self, asset_id: AssetId) -> EngineResult<TextureData> {
        let project_root = self.require_project_root()?;
        self.load_texture_data_at(project_root, asset_id)
    }

    /// Load decoded RGBA8 `TextureData` using an explicit project root path.
    pub fn load_texture_data_at(
        &self,
        project_root: &Path,
        asset_id: AssetId,
    ) -> EngineResult<TextureData> {
        let meta = self
            .assets
            .get(&asset_id)
            .ok_or_else(|| EngineError::not_found(format!("Texture asset {asset_id} not found")))?;
        if meta.kind != AssetKind::Texture {
            return Err(EngineError::validation(format!(
                "Asset {asset_id} is {:?}, expected Texture",
                meta.kind
            )));
        }

        if let Some(cache_rel) = &meta.compressed_cache_path {
            let cache_abs = project_root.join(cache_rel);
            if cache_abs.exists() {
                return read_cached_texture_zstd(&cache_abs);
            }
        }

        let source_abs = project_root.join(&meta.relative_path);
        parse_image_to_texture_data(&source_abs)
    }

    #[must_use]
    pub fn project_root(&self) -> Option<&Path> {
        self.project_root.as_deref()
    }

    fn require_project_root(&self) -> EngineResult<&Path> {
        self.project_root.as_deref().ok_or_else(|| {
            EngineError::validation(
                "AssetDatabase has no active project root; call load_or_init or import_file first",
            )
        })
    }

    fn insert_record(&mut self, meta: AssetMetadata) {
        self.sha256_index.insert(meta.sha256.clone(), meta.id);
        self.assets.insert(meta.id, meta);
    }

    fn scan_sidecars_recursive(&mut self, dir: &Path) -> EngineResult<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                self.scan_sidecars_recursive(&path)?;
            } else if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && name.ends_with(".meta.ron")
            {
                let meta = read_meta_sidecar(&path)?;
                self.assets.entry(meta.id).or_insert_with(|| {
                    self.sha256_index.insert(meta.sha256.clone(), meta.id);
                    meta
                });
            }
        }
        Ok(())
    }
}

fn ensure_asset_directories(project_root: &Path) -> EngineResult<()> {
    for rel in [
        "assets/meshes",
        "assets/textures",
        "assets/audio",
        "assets/materials",
        ".aurex_cache",
    ] {
        fs::create_dir_all(project_root.join(rel))?;
    }
    Ok(())
}

fn extract_extension(path: &Path) -> EngineResult<String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| !e.is_empty())
        .ok_or_else(|| {
            EngineError::invalid_input(format!("Asset file '{}' has no extension", path.display()))
        })?;
    Ok(ext)
}

fn sidecar_path_for(project_root: &Path, relative_path: &str) -> PathBuf {
    project_root.join(format!("{relative_path}.meta.ron"))
}

fn allocate_relative_path(
    project_root: &Path,
    source: &Path,
    kind: AssetKind,
    sha256: &str,
) -> EngineResult<String> {
    let subdir = match kind {
        AssetKind::Mesh => "assets/meshes",
        AssetKind::Texture => "assets/textures",
        AssetKind::Audio => "assets/audio",
        AssetKind::Material => "assets/materials",
        _ => "assets",
    };

    let file_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| EngineError::invalid_input("Invalid source file name"))?;

    let candidate = format!("{subdir}/{file_name}");
    let candidate_abs = project_root.join(&candidate);
    if !candidate_abs.exists() || paths_refer_to_same_file(source, &candidate_abs) {
        return Ok(candidate);
    }

    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("asset");
    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("bin");
    let short_hash = &sha256[..8.min(sha256.len())];
    Ok(format!("{subdir}/{stem}_{short_hash}.{ext}"))
}

fn paths_refer_to_same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn process_and_cache_asset(
    project_root: &Path,
    source: &Path,
    _dest_abs: &Path,
    ext: &str,
    source_bytes: &[u8],
    asset_id: AssetId,
) -> EngineResult<Option<String>> {
    match ext {
        "gltf" | "glb" => {
            let mesh = parse_gltf_to_mesh_data(source)?;
            let cache_rel = format!(".aurex_cache/{asset_id}.mesh.zst");
            write_cached_mesh_zstd(&mesh, &project_root.join(&cache_rel))?;
            Ok(Some(cache_rel))
        }
        "obj" => {
            let mesh = parse_obj_to_mesh_data(source)?;
            let cache_rel = format!(".aurex_cache/{asset_id}.mesh.zst");
            write_cached_mesh_zstd(&mesh, &project_root.join(&cache_rel))?;
            Ok(Some(cache_rel))
        }
        "blend" | "fbx" => {
            let temp_glb = project_root.join(format!(".aurex_cache/{asset_id}.converted.glb"));
            convert_via_blender(source, ext, &temp_glb)?;
            let mesh = parse_gltf_to_mesh_data(&temp_glb)?;
            let _ = fs::remove_file(&temp_glb);
            let cache_rel = format!(".aurex_cache/{asset_id}.mesh.zst");
            write_cached_mesh_zstd(&mesh, &project_root.join(&cache_rel))?;
            Ok(Some(cache_rel))
        }
        "png" | "jpg" | "jpeg" | "webp" | "tga" | "hdr" => {
            let tex = parse_image_to_texture_data(source)?;
            let cache_rel = format!(".aurex_cache/{asset_id}.tex.zst");
            write_cached_texture_zstd(&tex, &project_root.join(&cache_rel))?;
            Ok(Some(cache_rel))
        }
        "wav" | "ogg" | "flac" | "mp3" => {
            validate_audio_bytes(ext, source_bytes)?;
            Ok(None)
        }
        _ => Ok(None),
    }
}
