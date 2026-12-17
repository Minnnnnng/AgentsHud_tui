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
