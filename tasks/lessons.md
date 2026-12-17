# Lessons

- TUI visual parity feedback is a correctness issue, not only a style preference. When the user reports residual output or a missing header, reproduce it against the Go renderer and add a regression test.
- Prefer a full terminal repaint for every dirty Rust TUI frame until the renderer has proven diff correctness; partial diffs must not leave stale fragments during tab switches or data updates.
- Keep the `Agents` header title explicitly covered by tests whenever header counter styling changes.
