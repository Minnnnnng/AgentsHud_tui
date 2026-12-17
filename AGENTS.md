# AGENTS.md — `rex-agents-tui` Rust-only development rules

This repository now contains the native Rust implementation only. The historical Go implementation is preserved on the `backup/main-before-rust` branch and is not part of `main`.

## Hard performance rules

- Keep the terminal UI **zero-idle-burn**.
  - Do not add unconditional high-frequency timers.
  - The spinner must only run while at least one agent is `working`.
  - Notice expiry and other one-shot timers must not depend on a persistent polling tick.
- Keep the UI single-threaded and event-driven.
  - Local Rex access should prefer the direct Unix-socket IPC implementation in `src/ipc.rs`.
  - CLI fallback is allowed only when IPC is unavailable, remote access is required, or `--cli-only` is set.
- Keep external process calls out of hot rendering paths.
  - `git`, `lsof`, `sqlite3`, and `scutil` must remain cached or lazily loaded.
  - Do not introduce new subprocesses in `layout.rs`, `app.rs`, or `render`.
- Keep allocations low.
  - Avoid `serde_json::Value` in hot event paths.
  - Reuse buffers where practical.
  - Do not rebuild unchanged UI state or issue unnecessary repaints.
- Keep the binary small.
  - Prefer the standard library and existing lightweight dependencies.
  - Do not add a GUI framework, async runtime, CGo dependency, or terminal framework.

## Required validation

For changes to Rust source, documentation, or configuration:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

For direct IPC changes, also run the live local Rex integration test:

```bash
cargo test --lib direct_ipc_collects_from_local_server -- --ignored --nocapture
```

Performance-sensitive changes should also be checked with real `RSS` and idle CPU measurements.
