# Aurex Engine - Rejected Patterns & Mistakes to Never Repeat

All AI agents working in this repository MUST read this file and `/home/dollan/.local/share/drack/vault/AI-MEMORY/GLOBAL-REJECTED-PATTERNS.md` before writing code or docs.

## Project-Specific Rules & Guardrails

1. **Zero Zombie Hardcoding in Core/Runtime**: Never hardcode zombie, infection, horde, or apocalypse-specific gameplay rules in `aurex-core`, `aurex-ecs`, `aurex-scene`, `aurex-rendering`, `aurex-physics`, `aurex-audio`, `aurex-input`, or `aurex-editor-ui`. Those belong strictly to optional data-driven templates and user game projects.
2. **Rust Only**: Every engine crate, CLI, MCP server, benchmark, and test tool in this repository MUST be written in Rust (`.rs`).
3. **100% Safe, Zero-Panic Rust**: Workspace enforces `#![forbid(unsafe_code)]` and Clippy denies `unwrap_used`, `expect_used`, and `panic`.
4. **English Only & Vendor-Neutral AI Naming**: All code, comments, UI text, schemas, and docs must be in English and must never reference proprietary AI vendor names.
5. **No Em Dashes (U+2014) & No AI Buzzwords**: Follow `antislop` rules `R-02` and `R-16` across all UI strings and Markdown documents.
6. **No Fake Features or Fabricated Metrics**: Never ship dead UI buttons, fake FPS counters, or mock test/benchmark numbers. Mark unbacked features explicitly as `IN DEVELOPMENT` or `TOOLCHAIN MISSING`.
7. **16 GB RAM Build Safety**: Always build with `.cargo/config.toml` (`jobs = 3`, `mold`) and serialize concurrent `cargo` invocations across agents.
8. **Pin `winit = "0.30.13"` and `wgpu = "30.0"`**: Never upgrade `winit` to `0.31.0-beta` while using `egui-winit 0.37.0` / `egui-wgpu 0.37.0`. Always use `rusqlite` with `default-features = false, features = ["bundled"]`.
9. **No Flat Default-egui "Windows XP Newspaper" UI**: Never ship unstyled flat dark rectangles, ungrouped text lists, or default grey egui chrome. Always use layered tonal elevation, custom vector emblems/icons, sorting/filtering controls, and structured panels.
10. **Strict Neutral Studio Palette & Single Primary Accent (`#648BF4`)**: Never use bright yellow/amber primary buttons, rainbow toolbars with competing green/orange/cyan/purple buttons, loud colored project card borders, glassmorphism, neon, large SaaS cards everywhere, tiny hard-to-read text, or form-like single-page wizards. Use `#101114`/`#141519`/`#191B20`/`#202228` neutral surfaces, ONE accent (`#648BF4`), semantic colors strictly for status (`#57B894`/`#D3A65A`/`#D96B73`), bundled Inter + JetBrains Mono fonts (12-28px scale), cohesive 1.5px Lucide-style vector icons, icon-driven toolbars, and a 4-step New Game creator.
11. **No Flat Wireframe Dark-Mode "Morning Newspaper" Surfaces**: Even with the neutral dark palette, never leave panels, buttons, headers, or project/template cards as flat single-color rectangles with uniform 1px outlines and empty wireframe icon thumbnails. Build physical UE5-grade Z-depth using smooth vertical surface gradients, crisp 1px top specular bevels, deep recessed input wells with inner top shadows, multi-layer soft drop shadows, shaded miniature 3D stage previews on cards, and a live 3D-shaded PBR preview sphere in Materials.
