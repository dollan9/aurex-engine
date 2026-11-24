# Aurex Engine - AI Onboarding Guide

This guide enables any AI coding or game-development agent to orient quickly and work safely inside Aurex Engine.

## Reading Order
1. `REJECTED-PATTERNS.md`: Hard rules and rejected anti-patterns to avoid unconditionally.
2. `DEVELOPMENT_RULES.md`: Pure safe Rust (`#![forbid(unsafe_code)]`, zero `unwrap`/`expect`/`panic!`), English-only, vendor-neutral terminology, zero game hardcoding.
3. `docs/ARCHITECTURE.md` & `docs/AGENTS.md`: 21-crate module boundaries and 16 GB RAM serialized build instructions (`flock /tmp/aurex-cargo.lock cargo ...`).
4. `docs/ENGINE_FEATURE_MATRIX.md` & `docs/IMPLEMENTATION_STATUS.md`: Current verified vs `[IN DEVELOPMENT]` status of all 46 systems.
5. `docs/MCP_TOOLS.md` & `docs/CLI_REFERENCE.md`: Exact machine-readable command schemas and live editor IPC usage.

## Operational Protocol
- Inspect existing schemas under `schemas/` before extending world, save, entity, or blueprint formats.
- Never leak editor/AI/MCP/Drack crates into `apps/aurex-runtime`.
- Verify every Rust edit with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
