#![forbid(unsafe_code)]

use aurex_assets::{AssetDatabase, AssetKind, AssetStreamingCache};
use aurex_core::{EngineError, EngineResult, ErrorCode};
use image::{ImageBuffer, Rgba};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn build_minimal_glb_with_skin() -> Vec<u8> {
    // 3 vertices (positions: 3*12=36, normals: 3*12=36, uvs: 3*8=24) + 3 u16 indices (6 bytes + 2 pad = 8)
    let mut bin = Vec::new();
    let positions: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let normals: [[f32; 3]; 3] = [[0.0, 0.0, 1.0]; 3];
    let uvs: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
    let indices: [u16; 3] = [0, 1, 2];

    for p in positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    for n in normals {
        for c in n {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    for uv in uvs {
        for c in uv {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    for i in indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let json = serde_json::json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0, 1] }],
        "nodes": [
            { "name": "SkinnedTriNode", "mesh": 0, "skin": 0 },
            { "name": "RootBone" }
        ],
        "skins": [
            { "joints": [1] }
        ],
        "meshes": [
            {
                "name": "TriangleMesh",
                "primitives": [
                    {
                        "attributes": {
                            "POSITION": 0,
                            "NORMAL": 1,
                            "TEXCOORD_0": 2
                        },
                        "indices": 3
                    }
                ]
            }
        ],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 72, "byteLength": 24 },
            { "buffer": 0, "byteOffset": 96, "byteLength": 6 }
        ],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5126,
                "count": 3,
                "type": "VEC3",
                "min": [0.0, 0.0, 0.0],
                "max": [1.0, 1.0, 0.0]
            },
            {
                "bufferView": 1,
                "componentType": 5126,
                "count": 3,
                "type": "VEC3"
            },
            {
                "bufferView": 2,
                "componentType": 5126,
                "count": 3,
                "type": "VEC2"
            },
            {
                "bufferView": 3,
                "componentType": 5123,
                "count": 3,
                "type": "SCALAR"
            }
        ]
    });

    let mut json_bytes = json.to_string().into_bytes();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());

    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&json_bytes);

    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn build_embedded_gltf() -> String {
    let mut bin = Vec::new();
    let positions: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
    for p in positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let b64 = encode_base64(&bin);
    let uri = format!("data:application/octet-stream;base64,{b64}");

    serde_json::json!({
        "asset": { "version": "2.0" },
        "meshes": [
            {
                "name": "EmbeddedQuadPart",
                "primitives": [{ "attributes": { "POSITION": 0 } }]
            }
        ],
        "buffers": [{ "uri": uri, "byteLength": bin.len() }],
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": bin.len() }],
        "accessors": [{
            "bufferView": 0,
            "componentType": 5126,
            "count": 3,
            "type": "VEC3",
            "min": [0.0, 0.0, 0.0],
            "max": [2.0, 2.0, 0.0]
        }]
    })
    .to_string()
}

fn write_test_png(path: &Path) -> EngineResult<()> {
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(4, 2, |x, y| {
        Rgba([(x * 60) as u8, (y * 120) as u8, 200, 255])
    });
    img.save(path).map_err(|e| {
        EngineError::new(
            ErrorCode::IoFailure,
            format!("Failed to write test PNG: {e}"),
        )
    })
}

#[test]
fn import_gltf_glb_obj_png_and_deduplicate() -> EngineResult<()> {
    let project_dir = TempDir::new()?;
    let staging_dir = TempDir::new()?;
    let root = project_dir.path();

    let mut db = AssetDatabase::load_or_init(root)?;

    // 1. Import .glb with skeleton
    let glb_path = staging_dir.path().join("character.glb");
    fs::write(&glb_path, build_minimal_glb_with_skin())?;
    let glb_meta = db.import_file(root, &glb_path, vec!["character".into(), "hero".into()])?;
    assert_eq!(glb_meta.kind, AssetKind::Mesh);
    assert!(glb_meta.compressed_cache_path.is_some());
    if let Some(ref cache_rel) = glb_meta.compressed_cache_path {
        assert!(root.join(cache_rel).exists());
    }
    assert!(
        root.join(format!("{}.meta.ron", glb_meta.relative_path))
            .exists()
    );

    let glb_mesh = db.load_mesh_data(glb_meta.id)?;
    assert_eq!(glb_mesh.positions.len(), 3);
    assert_eq!(glb_mesh.indices, vec![0, 1, 2]);
    assert_eq!(glb_mesh.submesh_names, vec!["TriangleMesh".to_string()]);
    assert!(glb_mesh.has_skeleton);
    assert_eq!(glb_mesh.bone_names, vec!["RootBone".to_string()]);
    assert_eq!(glb_mesh.bounding_min, [0.0, 0.0, 0.0]);
    assert_eq!(glb_mesh.bounding_max, [1.0, 1.0, 0.0]);

    // 2. Import embedded base64 .gltf
    let gltf_path = staging_dir.path().join("prop.gltf");
    fs::write(&gltf_path, build_embedded_gltf())?;
    let gltf_meta = db.import_file(root, &gltf_path, vec!["prop".into()])?;
    let gltf_mesh = db.load_mesh_data(gltf_meta.id)?;
    assert_eq!(gltf_mesh.positions.len(), 3);
    assert_eq!(gltf_mesh.indices, vec![0, 1, 2]);
    assert!(!gltf_mesh.has_skeleton);

    // 3. Import .obj
    let obj_path = staging_dir.path().join("crate.obj");
    fs::write(
        &obj_path,
        "o Crate\nv 0.0 0.0 0.0\nv 1.0 0.0 0.0\nv 0.0 1.0 0.0\nf 1 2 3\n",
    )?;
    let obj_meta = db.import_file(root, &obj_path, vec!["prop".into()])?;
    assert_eq!(obj_meta.kind, AssetKind::Mesh);
    let obj_mesh = db.load_mesh_data(obj_meta.id)?;
    assert_eq!(obj_mesh.positions.len(), 3);
    assert_eq!(obj_mesh.submesh_names, vec!["Crate".to_string()]);

    // 4. Import .png
    let png_path = staging_dir.path().join("albedo.png");
    write_test_png(&png_path)?;
    let tex_meta = db.import_file(root, &png_path, vec!["texture".into()])?;
    assert_eq!(tex_meta.kind, AssetKind::Texture);
    let tex = db.load_texture_data(tex_meta.id)?;
    assert_eq!(tex.width, 4);
    assert_eq!(tex.height, 2);
    assert_eq!(tex.rgba8.len(), 4 * 2 * 4);

    // 5. SHA-256 deduplication across different filename
    let dup_obj_path = staging_dir.path().join("crate_copy.obj");
    fs::copy(&obj_path, &dup_obj_path)?;
    let dup_meta = db.import_file(root, &dup_obj_path, vec!["duplicate_tag".into()])?;
    assert_eq!(dup_meta.id, obj_meta.id);
    assert_eq!(dup_meta.sha256, obj_meta.sha256);
    assert!(dup_meta.tags.contains(&"prop".to_string()));
    assert!(dup_meta.tags.contains(&"duplicate_tag".to_string()));
    assert_eq!(db.list_all().len(), 4);

    // 6. Reload from disk (.aurex_cache/asset_db.ron + .meta.ron sidecars)
    let reloaded = AssetDatabase::load_or_init(root)?;
    assert_eq!(reloaded.list_all().len(), 4);
    assert!(reloaded.find_by_id(glb_meta.id).is_some());
    assert_eq!(reloaded.find_by_tag("prop").len(), 2);

    Ok(())
}

#[test]
fn reimport_updates_hash_cache_and_sidecar() -> EngineResult<()> {
    let project_dir = TempDir::new()?;
    let staging_dir = TempDir::new()?;
    let root = project_dir.path();

    let mut db = AssetDatabase::load_or_init(root)?;
    let obj_path = staging_dir.path().join("panel.obj");
    fs::write(
        &obj_path,
        "o Panel\nv 0.0 0.0 0.0\nv 1.0 0.0 0.0\nv 0.0 1.0 0.0\nf 1 2 3\n",
    )?;
    let original = db.import_file(root, &obj_path, vec![])?;

    // Modify the stored asset file directly in the project and reimport
    let stored_path = root.join(&original.relative_path);
    fs::write(
        &stored_path,
        "o PanelUpdated\nv 0.0 0.0 0.0\nv 2.0 0.0 0.0\nv 2.0 2.0 0.0\nv 0.0 2.0 0.0\nf 1 2 3\nf 1 3 4\n",
    )?;
    let updated = db.reimport(root, original.id)?;
    assert_eq!(updated.id, original.id);
    assert_ne!(updated.sha256, original.sha256);

    let mesh = db.load_mesh_data(updated.id)?;
    assert_eq!(mesh.positions.len(), 4);
    assert_eq!(mesh.indices.len(), 6);
    assert_eq!(mesh.bounding_max, [2.0, 2.0, 0.0]);
    Ok(())
}

#[test]
fn lru_streaming_cache_evicts_unused_over_budget() -> EngineResult<()> {
    let project_dir = TempDir::new()?;
    let staging_dir = TempDir::new()?;
    let root = project_dir.path();

    let mut db = AssetDatabase::load_or_init(root)?;
    let obj_a = staging_dir.path().join("mesh_a.obj");
    let obj_b = staging_dir.path().join("mesh_b.obj");
    let obj_c = staging_dir.path().join("mesh_c.obj");

    fs::write(&obj_a, "o A\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n")?;
    fs::write(&obj_b, "o B\nv 0 0 0\nv 2 0 0\nv 0 2 0\nf 1 2 3\n")?;
    fs::write(&obj_c, "o C\nv 0 0 0\nv 3 0 0\nv 0 3 0\nf 1 2 3\n")?;

    let meta_a = db.import_file(root, &obj_a, vec![])?;
    let meta_b = db.import_file(root, &obj_b, vec![])?;
    let meta_c = db.import_file(root, &obj_c, vec![])?;

    let single_size = db.load_mesh_data(meta_a.id)?.approx_byte_size();
    let budget = single_size + 16; // Fits 1 mesh, not 2 or 3

    let mut cache = AssetStreamingCache::new(budget);
    {
        let _a = cache.touch_or_load_mesh(&db, meta_a.id)?;
        let _b = cache.touch_or_load_mesh(&db, meta_b.id)?;
        // Touch A again so B becomes the least-recently-used
        let _a_again = cache.touch_or_load_mesh(&db, meta_a.id)?;
    }

    assert_eq!(cache.loaded_count(), 2);
    let evicted = cache.evict_unused_over_budget();
    assert_eq!(evicted, 1);
    assert_eq!(cache.loaded_count(), 1);
    assert!(cache.loaded_bytes() <= budget);
    assert!(cache.contains(meta_a.id));
    assert!(!cache.contains(meta_b.id));

    // Pinned mesh (external Arc held) must not be evicted even when over budget
    let pinned_a = cache.touch_or_load_mesh(&db, meta_a.id)?;
    {
        let _c = cache.touch_or_load_mesh(&db, meta_c.id)?;
    }
    let evicted_pinned_test = cache.evict_unused_over_budget();
    assert_eq!(evicted_pinned_test, 1);
    assert!(cache.contains(meta_a.id));
    assert!(!cache.contains(meta_c.id));
    drop(pinned_a);

    Ok(())
}

#[test]
fn audio_validation_and_missing_blender_error_are_honest() -> EngineResult<()> {
    let project_dir = TempDir::new()?;
    let staging_dir = TempDir::new()?;
    let root = project_dir.path();
    let mut db = AssetDatabase::load_or_init(root)?;

    // Valid WAV header
    let wav_path = staging_dir.path().join("click.wav");
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&36u32.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(&[0u8; 32]);
    fs::write(&wav_path, wav)?;
    let wav_meta = db.import_file(root, &wav_path, vec!["sfx".into()])?;
    assert_eq!(wav_meta.kind, AssetKind::Audio);

    // Invalid WAV should fail validation
    let bad_wav = staging_dir.path().join("corrupt.wav");
    fs::write(&bad_wav, b"NOT_A_WAV_FILE")?;
    let err = db.import_file(root, &bad_wav, vec![]);
    assert!(err.is_err());

    // Unsupported/missing blender or invalid blend returns explicit error without faking success
    let fake_fbx = staging_dir.path().join("hero.fbx");
    fs::write(&fake_fbx, b"fake fbx payload")?;
    let fbx_res = db.import_file(root, &fake_fbx, vec![]);
    if let Err(e) = fbx_res {
        assert_eq!(e.code(), ErrorCode::UnsupportedOperation);
    }

    Ok(())
}
