# Aurex Engine - Development Rules

1. **100% Rust Implementation**: All engine subsystems, editor apps, CLI, MCP server, benchmarks, and integration tests are written in Rust (`.rs`).
2. **Safe, Panic-Free Code**: `#![forbid(unsafe_code)]` is enforced workspace-wide; Clippy denies `unwrap_used`, `expect_used`, `panic`, `todo`, and `unimplemented`.
3. **English Only & Vendor-Neutral Terminology**: All code, comments, UI labels, schemas, and docs must be written in English with vendor-neutral AI terminology.
4. **Zero Game-Specific Hardcoding in Core**: Survival, horror, zombie, or RPG rules never live inside core/runtime crates. They exist strictly as toggleable templates, data presets, or user-authored scripts/blueprints.
5. **Single-Authority Simulation Invariant**: Every entity has one authoritative persistent `EntityUuid`. Active 3D ECS entities and background data records transfer authority atomically without duplication.
6. **Honest Status & Measured Metrics**: Never fake FPS, benchmark numbers, or pass results. Mark unbacked UI features clearly (`IN DEVELOPMENT` or `TOOLCHAIN MISSING`).
7. **Verification Gate Before Any Commit**:
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
