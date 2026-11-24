# Aurex Engine - Native CLI Reference (`aurex`)

`aurex` (`apps/aurex-cli`) exposes the full 60-command engine layer, live editor control, diagnostics, and hardware benchmarking directly from the shell.

## Subcommands
- **`aurex exec <COMMAND_ID> [--params '<json>'] [--dry-run]`**: Execute any of the 60 registered `CommandEngine` commands (`project.*`, `entity.*`, `prefab.*`, `save.*`, `brain.*`, `blueprint.*`, `asset.*`, `simulation.*`) and print structured JSON.
- **`aurex batch <FILE.json>`**: Execute an ordered JSON array of `CommandRequest` objects cleanly.
- **`aurex list-commands`**: Emit all 60 registered commands, categories, permissions, and JSON schemas.
- **`aurex doctor`**: Inspect host CPU, RAM, Vulkan GPU / VRAM telemetry, `rust-analyzer`, `blender`, and local knowledge DB connectivity.
- **`aurex benchmark [--all] [--npcs <N>] [--creatures <N>]`**: Run deterministic CPU/RAM/disk persistence benchmarks and report measured timings in JSON.

## Global Flags
- `--project <PATH>`: Open an existing project root directory prior to executing a command.
- `--ipc`: Forward `exec`/`batch` calls to a running `aurex-editor` instance via authenticated `127.0.0.1` IPC (`~/.local/state/aurex-engine/ipc.json`).

## Binary Flags Reference
- **`aurex-editor`**: `--project <DIR>`, `--workspace <NAME>`, `--demo-scene`, `--smoke-test`, `--headless-screenshot <OUT.png>`
- **`aurex-mcp`**: `--project <DIR>`, `--ipc`, `--self-test`
- **`aurex-runtime`**: `--project <DIR>`, `--headless`, `--verify-frames <N>`, `--verify-png <OUT.png>`
