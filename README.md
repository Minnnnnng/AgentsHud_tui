---
version: v1.0
---

# Rex Agents TUI

Terminal UI (Go + [Bubble Tea](https://github.com/charmbracelet/bubbletea)) port of [rex-agents-hud](https://github.com/justinyanme/rex-agents-hud): watch running coding agents across local and remote Rex hosts, sorted by attention priority, and jump to the agent's pane with Enter.

## 变更记录

| 版本 | 日期       | 变更内容           |
| ---- | ---------- | ------------------ |
| v1.0 | 2026-12-17 | 初稿完成，覆盖采集、TUI、跳转与 statusline |

## Features

- Aggregates the local Rex server and every host from `rex hosts --json`, polling each in one `rex do -e` process per host.
- Detects built-in `pi`, `agy`, `claude`, `codex`, `opencode`, `amp`, `aider`, `gemini`, `crush` from foreground processes, ancestors, and program status (`agent_list.lua` / `RexAgentsHUD.swift` rules); the whitelist is user-configurable in TOML.
- States `blocked` > `error` > `done` > `working` > `idle` > `unknown`, with braille spinner for working agents and progress percent when reported.
- Event-driven refresh via `rex events --all --json` with a 150 ms debounce, plus a fallback interval.
- Session/project/window grouping with host separators, `here` marker for the focused local pane, filter, host tabs, offline/connecting states, and a jump notice line.
- Title parsing for `pi` / `agy` / `codex`, including the local Antigravity CLI summaries DB read (via `lsof` + `sqlite3` when present).
- Nerd Font icons for hosts, projects, agents and states, with `--no-icons` falling back to plain glyphs for terminals without a Nerd Font.
- Single-line `--statusline` mode for tmux or Rex status bars.

## Build

```bash
go build -o rex-agents-tui .
```

Requires Go 1.27+ and the `rex` CLI (`REX_BIN` overrides discovery; otherwise `PATH` then standard install paths).

## Usage

```bash
rex-agents-tui                 # local + remote hosts
rex-agents-tui --no-remote     # local only
rex-agents-tui --interval 3s   # fallback poll interval (default 5s)
rex-agents-tui --no-icons      # plain glyphs for terminals without a Nerd Font
rex-agents-tui --statusline    # print one summary line and exit
```

### Agent whitelist

Built-in agent defaults are loaded first. Extend or override them in:

```text
~/.config/agentsHud/settings.toml
```

On the first launch, the app creates this file with the built-in whitelist. It never overwrites an existing settings file.

Example:

```toml
# key: process name or program_status app name
# value: canonical agent name shown by the TUI
[agents]
my-agent = "myagent"
codex = "custom-codex"
```

The settings file is optional; missing settings leave the built-in whitelist unchanged. Set `XDG_CONFIG_HOME` to use `$XDG_CONFIG_HOME/agentsHud/settings.toml` instead.

### Keys

| Key | Action |
| --- | --- |
| `j` / `k` / `↓` / `↑` | Move selection |
| `g` / `G` | First / last agent |
| `/` | Filter agents (live); `Enter` apply, `Esc` clear |
| `Tab` / `Shift+Tab` (or `]` / `[`) | Cycle host filter (`All` → each host) |
| `Enter` | Jump: `session.focus_block`, `open -a Rex`, then `session.select` |
| `r` | Refresh all hosts now |
| `Esc` | Clear filter |
| `q` / `Ctrl+C` | Quit |

### tmux integration

Popup on a key, replacing the macOS global hotkey:

```tmux
bind-key a display-popup -E -w 80% -h 70% '/path/to/rex-agents-tui'
```

Status bar summary (update as often as `status-interval`):

```tmux
set -g status-interval 5
set -g status-right '#(rex-agents-tui --statusline)'
```

### Rex integration

Open as a Rex block/window:

```bash
rex run --shell=none -- /path/to/rex-agents-tui
```

Or bind an action in `init.lua`:

```lua
rex.action{
  name = "agent_tui",
  run = function()
    rex.exec.start({"rex", "run", "--shell=none", "--", "/path/to/rex-agents-tui"}, { detach = true })
  end,
}
rex.bind("alt+cmd+a", "agent_tui")
```

## Jump behavior

- Local: `rex api call session.focus_block`, `open -a Rex` (macOS only), then `rex -C <Rex.app client> do session.select session_id=… window_id=…`.
- Remote: same with `-S <host>` and an 8 s timeout; errors classify closed panes and timeouts.
- If `session.select` fails with the Remote Control refusal, the notice line shows `Enable Remote Control in Rex Settings → General` (same as the macOS HUD).

## 与 macOS 版的差异

| macOS HUD | TUI |
| --- | --- |
| Menu bar counters + popover | Full-screen TUI / tmux popup |
| Global shortcut `⌥⇧A` | tmux `bind-key` or Rex `rex.bind` |
| Pinned floating panel | Not possible in a terminal |
| Accessibility `AXRaise` | `open -a Rex` |
| Settings view (shortcut config) | Dropped; keybinding lives in tmux/Rex config |

## Development

```bash
gofmt -l .        # should print nothing
go vet ./...
go test ./...
```

Key files:

- `internal/agents/collect.lua`: one-process per-host API fan-out (attaches/detaches each session).
- `internal/agents/resolve.go`: whitelist, status priority, title parsing, sorting.
- `internal/agents/jump.go`: focus/session.select and Rex.app client resolution.
- `internal/agents/events.go`: `rex events --all --json` watcher with debounce.
- `internal/ui/`: Bubble Tea model, lipgloss styles, list rendering.
