# Aurex Engine - Known Issues & Technical Boundaries

In accordance with Development Rule #6, all current limitations and external toolchain dependencies are documented transparently:

1. **Windows Cross-Compilation Binary Packaging on Linux**:
   - `game.build` packages cross-platform project manifests, worlds, Zstd assets, and SQLite initial saves for both `linux_x64` and `windows_x64`.
   - Copying a prebuilt Windows `.exe` binary on a Linux host requires `x86_64-pc-windows-gnu` (not configured on the CachyOS host). When built on Linux for `windows_x64`, `build_report.json` honestly records `executable_copied = false` with `TOOLCHAIN MISSING`.
2. **External Host Tool Detection (`aurex doctor`)**:
   - `blender` is detected on `$PATH` (`true`), supporting `.blend` -> `.glb` conversion automatically; when absent on other machines, `AssetDatabase::import_file` returns `TOOLCHAIN MISSING`.
   - `rust-analyzer` is currently not installed on `$PATH` (`false`); `ScriptManager::compile_project_scripts` falls back gracefully to structured `cargo check --message-format=json` diagnostics without blocking script compilation or editing.
   - Direct `.glb`, `.gltf`, `.obj`, `.png`, `.jpg`, `.wav`, `.mp3`, `.flac`, `.ogg` import in pure Rust.
3. **Host 16 GB RAM Build Concurrency**:
   - Full workspace compilation with `wgpu`, `bevy_ecs`, `rapier3d`, and `egui` approaches host memory limits under unconstrained Cargo parallelism when `systemd-oomd` is active. `.cargo/config.toml` sets `build.jobs = 3` and `mold` linking, and agent docs require `flock /tmp/aurex-cargo.lock`.
4. **Script Hot-Reload vs Workspace Compile**:
   - `script.compile` executes `cargo check` and returns full structured diagnostics; dynamic `dlopen`/`libloading` reload of compiled `.so` game logic into a running Editor process without restart is deferred (`RustPlugin` registration works statically and at project runtime build time).
5. **Specialized Secondary UI Tabs (`IN DEVELOPMENT`)**:
   - Underlying crates for Materials, Runtime UI, GPU Particle Billboards, Animation/IK, and Audio Mixing are implemented and unit-tested, while their dedicated visual graph/timeline workspaces are explicitly labeled `[IN DEVELOPMENT]` in the Editor UI rather than faking placeholder data.
