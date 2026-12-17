# Rex Agents TUI

A low-memory, zero-idle-burn terminal UI for monitoring coding agents running in [Rex](https://rex.superlogical.com/).

This branch contains the native Rust implementation with direct local Rex IPC support. The Go implementation remains available on `backup/main-before-rust` for reference.

## Features

- Single-process, single-threaded terminal UI
- Direct local Rex Unix-socket IPC with automatic CLI fallback
- Host, session, project, and agent grouping
- Real-time filtering and host tabs
- Jump to the selected agent's Rex pane
- Optional Nerd Font icons or plain text mode
- Low memory footprint and no idle CPU burn
- No persistent `rex events` subprocess

## Requirements

- macOS
- Rust 1.82 or newer
- The `rex` CLI available on `PATH`, or configured with `REX_BIN`
- A running local Rex server for direct IPC

## Build

```bash
cargo build --release
```

The optimized binary is written to:

```text
target/release/rex-agents-tui
```

## Run

Start the UI directly:

```bash
./target/release/rex-agents-tui
```

Or install and run from a chosen directory:

```bash
cargo install --path .
rex-agents-tui
```

### Command-line options

- `--no-remote` — monitor only the local Rex server
- `--interval <dur>` — fallback refresh interval, default `5s`
- `--no-icons` — use plain text instead of Nerd Font icons
- `--no-events` — disable event-stream watching and rely on the refresh interval
- `--cli-only` — force the CLI fallback transport instead of direct IPC

Example:

```bash
rex-agents-tui --no-remote --no-icons
```

## Keyboard shortcuts

- `j` / `k` — move selection down / up
- `g` / `G` — jump to first / last agent
- `/` — start filtering
- `Enter` — jump to the selected agent
- `Tab` / `Shift+Tab` — switch host tabs
- `q` — quit

## Architecture

- `src/ipc.rs` — direct Rex WebSocket IPC client
- `src/cli.rs` — `rex` CLI fallback transport
- `src/layout.rs` — terminal layout and rendering
- `src/app.rs` — UI state machine
- `src/runtime.rs` — single-threaded event loop
- `src/input.rs` — terminal input parser
- `src/domain.rs` — host and agent models
- `src/resolve.rs` — agent resolution and sorting
- `src/settings.rs` — settings loading and whitelist configuration

## Development

Run the test suite:

```bash
cargo test
```

Run the linter:

```bash
cargo clippy --all-targets -- -D warnings
```

Build the optimized binary:

```bash
cargo build --release
```
