# Aurex Engine - Architectural Decision Records (Summary)

Full machine-tracked ADRs are also stored in the local Drack Knowledge OS (`proj_461061cff4100f14697bb45bdd5ad262`, `adr_ad06872d797077a5`).

1. **Native Desktop Stack (`winit 0.30.13` + `wgpu 30.0.2` + `egui 0.37.0` + `egui_dock 0.22.0`)**:
   - Selected over Electron/Chromium to achieve low baseline memory footprint, direct Vulkan/Wayland/X11 integration on CachyOS, and shared device/surface ownership between the 3D PBR renderer and native editor UI.
2. **Modular 21-Crate Cargo Workspace with `aurex-session` Hub**:
   - Core/ECS (`aurex-core`, `aurex-ecs`) stay strictly minimal so `aurex-runtime` links only required runtime crates and never pulls in `egui`, `aurex-mcp`, `aurex-cli`, or Drack.
3. **Single Command Authority (`CommandEngine` + Loopback Authenticated IPC)**:
   - GUI interactions, CLI invocations (`aurex`), MCP calls (`aurex-mcp`), and tests share one JSON-schema-validated `CommandEngine` with dry-run, transaction snapshot/rollback, undo/redo, and audit log tracking.
4. **Pure Safe Rust + Panic-Free Policy**:
   - Workspace `[workspace.lints]` enforces `unsafe_code = "forbid"` and denies `unwrap_used`, `expect_used`, `panic`, `todo`, and `unimplemented`.
5. **SQLite WAL (`rusqlite` bundled) + Zstd World Persistence**:
   - Enables atomic transactional delta chunk saves, structural part damage persistence, compressed entity state, and SHA-256 integrity checks (`verify_integrity`).
6. **Constrained 16 GB Host Build Strategy**:
   - Pinned `build.jobs = 3` + `mold` in `.cargo/config.toml` and `flock /tmp/aurex-cargo.lock` to eliminate `systemd-oomd` OOM kills during parallel compilation.
