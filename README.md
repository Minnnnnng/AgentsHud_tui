# Rex Agents TUI

A low-memory, zero-idle-burn terminal UI for monitoring coding agents running in [Rex](https://rex.superlogical.com/).

This branch contains the native Rust implementation with direct local Rex IPC support.

## Features

- Single-process, single-threaded terminal UI
- Direct local Rex Unix-socket IPC with automatic CLI fallback
- Host, session, project, and agent grouping
- Read-only list view and dynamic board view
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

## Configuration

The settings file is created at `$XDG_CONFIG_HOME/agentsHud/settings.toml`, or `~/.config/agentsHud/settings.toml` by default. A new file contains all built-in agent aliases, their icons, and the default view. Existing files are never overwritten.

```toml
[agents]
# process/app name = { canonical agent name, optional Nerd Font icon }
codex = { name = "codex", icon = "\uF169" }
claude = { name = "claude", icon = "\uF0AE2" }
antigravity-cli = { name = "agy", icon = "\uF0674" }
# icon may be omitted to use the robot fallback, or set to "" to hide it
pi = { name = "pi", icon = "" }

[ui]
# supported values: list, board
default_view = "list"
```

The legacy string syntax is still supported:

```toml
[agents]
codex = "codex"
```

An inline entry without `icon` uses the robot fallback icon. Setting `icon = ""` hides the icon in icon mode. `--no-icons` ignores all icon configuration and uses the plain-text fallback.

## Keyboard shortcuts

### Board

- `v` — toggle board / list view
- `j` / `k` — move within the current board lane
- `h` / `l` — move between board lanes
- `Tab` / `Shift+Tab` — focus and expand a collapsed board lane
- `[` / `]` — switch host
- `/` — search
- `Enter` — jump to the selected agent
- `q` — quit

### List

- `j` / `k` — move selection down / up
- `g` / `G` — jump to first / last agent
- `/` — focus the search box
- `Enter` — jump to the selected agent
- `Tab` / `Shift+Tab` — switch host tabs
- `q` — quit

### Search

- `/` — focus the search box
- `Enter` — commit the query and focus the first result; if there are no matches, keep the search box focused
- `j` / `k` — move through search results after the query is committed
- `Enter` — jump to the selected search result
- `/` — refocus the search box from the result list
- `Tab` / `Shift+Tab` — switch host tabs while editing or browsing results
- `Ctrl+U` — clear the query
- `Esc` — clear the query and leave search mode

Empty results show a horizontally centered white cat. Its tail and eyes alternate between the two provided frames every 500ms. One of ten programmer jokes is randomly selected for each empty-result search and stays fixed until the next empty-result search. The animation timer runs only while the empty-result state is active.

While the search box is focused, printable shortcut characters such as `j`, `k`, `r`, `q`, `[`, `]`, and `/` are inserted into the query.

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
