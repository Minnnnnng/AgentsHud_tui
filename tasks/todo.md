# Bubble Tea v2 migration

- [x] Update dependencies to Bubble Tea v2.4.1 and Lip Gloss v2.1.1.
- [x] Migrate Bubble Tea imports and key handling to v2.
- [x] Migrate rendering to `tea.View` and move alt screen into the view.
- [x] Migrate adaptive styling to the v2 background-color event flow.
- [x] Update UI tests for v2 APIs and add migration-focused coverage.
- [x] Run formatting, tests, vet, and build.

## Review

- Migrated the UI to Bubble Tea `v2.4.1` and Lip Gloss `v2.1.1`.
- Replaced the v1 `View() string` contract with a v2 `tea.View`; alt screen is now owned by the view.
- Replaced `tea.KeyMsg` with `tea.KeyPressMsg` and migrated text input to `msg.Text`.
- Replaced global adaptive style variables with per-model styles rebuilt from `BackgroundColorMsg`.
- Added coverage for alt screen, text input, and light/dark background selection.
- Verified with `go test ./...`, `go vet ./...`, `go build ./...`, and an interactive PTY smoke test that exits cleanly.

# Mouse event removal

- [x] Remove Bubble Tea mouse mode and `View.OnMouse`.
- [x] Remove card click mapping and mouse-triggered jump handling.
- [x] Restore keyboard-only Enter jump behavior and help text.
- [x] Update tests to assert mouse events are disabled.
- [x] Run formatting, tests, vet, and build.

## Review

- Mouse mode is now `tea.MouseModeNone`, and `View.OnMouse` is nil.
- Card rendering no longer tracks click targets or visible-agent indices for mouse activation.
- `Enter` remains the only agent jump interaction.
- Verified with `go test -count=1 ./...`, `go vet ./...`, and `go build ./...`.

# Session grouping and host separators

- [x] Add a regression test for same-session cards staying together across multiple sessions.
- [x] Group visible agents by `SessionID` and render the session label on its own line.
- [x] Render a horizontal separator between visible hosts in All view.
- [x] Run formatting, tests, vet, and build.

## Review

- Agents are grouped by session first, then project/context; all cards from one session stay contiguous.
- Session labels render on their own line, while project/context remains available as a nested line.
- All view inserts one muted horizontal rule between rendered host blocks.
- Selection now uses the same grouped display order as rendering, so Enter targets match the highlighted card.

# Custom agent card titles

- [x] Add a regression test proving configured agents parse task titles instead of always falling back to their names.
- [x] Generalize terminal-title prefix parsing for the configured canonical agent name while preserving built-in special cases.
- [x] Run formatting, tests, and vet.

## Review

- Root cause: `resolveTitle` only attempted task-title parsing for hardcoded `pi`, `agy`, and `codex`; every configured canonical agent fell through to the agent name.
- Title parsing now uses the configured canonical agent name as its prefix while preserving the existing `pi`, `agy`, and `codex` behavior.
- Added a regression test for `my-agent = "myagent"` parsing `myagent - custom task - app` into `custom task`.
- Verified with `gofmt -l .`, `go test ./...`, `go vet ./...`, and `go build ./...` using a sandbox-local Go cache.

# Host-aligned hierarchy indentation

- [x] Align session labels with the host label.
- [x] Align project/file names with the host label.
- [x] Align agent card borders with the host label.
- [x] Add a regression test for the shared left edge.
- [x] Run formatting, tests, vet, and build.

## Review

- Host, session, project/file, and card borders now all start at the same one-space left margin.
- Card inner width was adjusted so moving the card left does not shrink its rendered width.
- Verified with `go test -count=1 ./...`, `go vet ./...`, and `go build ./...`.

# Project branch and hierarchy styling

- [x] Stop showing session/context after project names.
- [x] Detect the current Git branch for each agent's working directory.
- [x] Render the project line as folder icon + project name + branch icon + branch name when available.
- [x] Render session labels in muted gray.
- [x] Add blank lines above and below host dividers.
- [x] Add regression coverage for branch rendering, muted sessions, and divider padding.
- [x] Run formatting, tests, vet, and build.

## Review

- Project lines no longer display the session/context label.
- `Agent.Branch` is resolved from each agent's working directory using `git rev-parse --abbrev-ref HEAD`; non-git folders simply omit the branch.
- Session labels now use the existing muted gray style.
- Host separators render as a blank line, the rule line, and another blank line.
- Verified with `go test -count=1 ./...`, `go vet ./...`, and `go build ./...`.

# Git branch visibility fix

- [x] Replace `git rev-parse --abbrev-ref HEAD` with `git symbolic-ref --short HEAD`.
- [x] Keep the first non-empty branch when grouping agents in the same project.
- [x] Add regression coverage for an unborn Git branch.
- [x] Run formatting, tests, vet, and build.

## Review

- `rev-parse --abbrev-ref HEAD` fails on a repository with no commits yet, even though a branch name exists.
- Branch lookup now uses `git symbolic-ref --short HEAD`, which works on unborn branches such as `main`.
- Project grouping no longer stays empty if the first agent has no branch but a later agent does.
- Verified with `go test -count=1 ./...`, `go vet ./...`, and `go build ./...`.

# Branch change summary

- [x] Count working-tree changes with `git status --porcelain`.
- [x] Show `±N` after the branch name when the project has changes.
- [x] Show `clean` after the branch name when the project has no changes.
- [x] Color dirty summaries with the warning style and clean summaries with the done style.
- [x] Add regression coverage for unborn branches, change counts, and colored UI rendering.
- [x] Run formatting, tests, vet, and build.

## Review

- `Agent.BranchChanges` records the number of changed working-tree entries for each agent.
- Project grouping keeps the largest change count among agents in the same project.
- Dirty projects render as `⎇ branch ±N` in warning color; clean projects render as `⎇ branch clean` in done color.
- Verified with `go test -count=1 ./...`, `go vet ./...`, and `go build ./...`.

# Git working tree status

- [x] Read the Git branch and porcelain change count for each agent project directory.
- [x] Show dirty and clean branch status on the project line.
- [x] Add backend and UI regression coverage.
- [x] Run formatting, tests, vet, and build.

## Review

- Git branch lookups now cache both the branch name and working-tree change count.
- Project lines show `±N` for dirty repositories and `clean` for clean repositories.
- The porcelain parser handles empty output without counting it as one change.
- Verified with `gofmt -l .`, `go test ./...`, `go vet ./...`, and `go build ./...`.

# Yellow folder icon

- [x] Add a dedicated yellow style for the folder icon.
- [x] Render the folder icon independently from the project title.
- [x] Add regression coverage for the folder icon foreground color.
- [x] Run formatting, tests, vet, and build.

## Review

- Folder icons use yellow: ANSI 136 on light backgrounds and ANSI 220 on dark backgrounds.
- Project names keep the existing bold style.
- Verified with `go test -count=1 ./...`, `go vet ./...`, `go build ./...`, and `git diff --check`.

# Agent title half-width truncation

- [x] Limit the agent card’s left column to 50% of the card’s inner width.
- [x] Preserve ANSI styling while truncating long titles.
- [x] Add a narrow-screen regression test for the 50% limit.
- [x] Run formatting, tests, vet, and build.

## Review

- Agent title, icon, and current-pane marker now occupy at most half of the card’s inner width.
- Long titles are truncated with `…` before the right-side status pill is laid out.
- Verified with `go test -count=1 ./...`, `go vet ./...`, `go build ./...`, and `git diff --check`.

# Here marker outside title truncation

- [x] Truncate only the agent title and icon to 50% of the card’s inner width.
- [x] Append the `here` marker after the truncated title.
- [x] Prefer the left column during two-column layout so the `here` suffix remains visible.
- [x] Add regression coverage for the `here` suffix following a truncated title.
- [x] Run formatting, tests, vet, and build.

## Review

- The 50% title limit no longer consumes the `here` marker.
- `here` is rendered after the truncated title and remains visible on narrow cards.
- The right-side status pill is truncated instead when the left column needs priority.
- Verified with `go test -count=1 ./...`, `go vet ./...`, `go build ./...`, and `git diff --check`.

# Host divider spacing

- [x] Remove the blank line above host dividers while keeping the blank line below.
- [x] Update the divider height and regression test.
- [x] Run targeted UI tests and basic checks.

## Review

- Host dividers now render as the rule followed by one blank line, with no leading blank line.
- Verified with the host divider test, `go test ./internal/ui`, `gofmt -l .`, and `git diff --check`.

# Host dividers and header layout

- [x] Change host dividers from solid rules to dashed rules.
- [x] Align the Agents header with host names below.
- [x] Right-align the first-line status counters to the terminal edge.
- [x] Add regression coverage for dashed dividers and header layout.
- [x] Run formatting, UI tests, full tests, and vet.

## Review

- Host dividers now use `╌` and retain one blank line below with no blank line above.
- The `Agents` title and host names share the same one-space left margin.
- Status counters are laid out to the exact terminal width on the first line.
- Verified with `gofmt -l .`, `go test ./internal/ui -count=1`, `go test ./...`, `go vet ./...`, and `git diff --check`.

# List mode view-toggle footer hint

- [x] Show the existing `v` view-toggle shortcut in the normal list-mode footer.
- [x] Add a regression test asserting `v board` appears in the list footer.
- [x] Run formatting, clippy, tests, and release build.

## Review

- The normal list-mode footer now includes `v board` alongside navigation, filter, host, and quit shortcuts.
- Added `list_footer_shows_view_toggle_shortcut` as a regression test.
- Verified with `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo build --release`.

# Memory footprint reduction

- [x] Make `App` agent accessors borrow (`Vec<&Agent>` / `Option<&Agent>`) instead of cloning every `Agent`.
- [x] Add allocation-free `active_agent_count()` and reuse it in `handle_key`, `clamp_selection`, `reconcile_selection`, and render.
- [x] Remove the never-read `Agent::context` field.
- [x] Resolve path: borrow agent names from the whitelist, borrow `ResolvedStatus` strings, make `AgentState::parse` allocation-free, build `search_key` with one allocation.
- [x] Stop `refresh_all` / `refresh_local` from cloning every host and agent on each refresh.
- [x] IPC: parse JSON from bytes, reuse a write buffer, serialize requests from borrow-only structs instead of `serde_json::Value`, release oversized read buffers.
- [x] Layout: borrow group keys in `group_sessions` / `board_lanes`, move lines out of `slice_viewport`, fast-path `truncate_line`, pre-size `styled` / `two_column` / `pad_to_width`.
- [x] Reuse `Reactor` pollfd and event buffers across `wait` calls.
- [x] Events: drop per-event lowercase allocations and the `OnceLock<HashSet>`.
- [x] Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo build --release`, and the live direct-IPC test.

## Review

- `App::visible_agents` / `active_agents` / `selected_agent` / `board_lane_agents` now return references; `update_agents` and `reconcile_selection` no longer deep-clone agent lists several times per keypress or refresh.
- Refresh no longer clones `app.hosts` (which cloned every `Agent` once per cycle); only the host id and cold flag are read.
- Per-agent heap strings dropped from ~19 to 17 (`context` removed) and `search_key` is built in a single pre-sized allocation.
- Layout grouping (`group_sessions`, `board_lanes`) borrows project/branch/session strings, viewport slicing moves owned lines instead of cloning them, and the common no-truncation paths allocate once at exact size.
- IPC messages decode straight from `&[u8]`, request payloads serialize from stack structs, and the frame write buffer is reused; frame buffers above 32 KB are shrunk after collection.
- Live process check (160x40 pty, `--no-remote`, `vmmap --summary`): live malloc bytes 60 KB -> 43 KB; footprint after 400 nav keys 2064K -> 1920K, after 80 view toggles 2256K -> 2112K, after 12 s idle 2016K -> 1904K. Growth plateaus at ~2.0 MB after 800 keys, so the remaining footprint is allocator high-water from transient render strings, not retained state.
- Verified with `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo build --release`, and `cargo test --lib direct_ipc_collects_from_local_server -- --ignored --nocapture`.
