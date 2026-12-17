# ADR 0001: Add a read-only board view

## Status

Accepted

## Context

The current list view is useful, but it is harder to see the overall state of many agents at once. A Notion-style board can make the state distribution and project grouping easier to scan.

## Decision

Add a second read-only view to the TUI:

1. Toggle with `v`.
2. Group agents by status lane:
   - `Working`: `working` + `blocked`
   - `Other`: `error` + `unknown`
   - `Done`
   - `Idle`
3. Group each lane by project folder.
4. Use square cards with:
   - agent icon + name
   - project folder name
   - agent title, at most two lines
5. Use `Tab` / `Shift+Tab` to page lanes on narrow terminals.
6. Keep the board read-only; agent state is sourced from Rex and never mutated by the UI.
7. Do not introduce a GUI framework, an async runtime, or persistent high-frequency timers.

## Consequences

- Board view is a display mode only.
- Wide terminals show all four lanes side by side.
- Narrow terminals show one lane at a time and page with `Tab` / `Shift+Tab`.
- The existing list view remains the default.
- Existing performance and single-threaded constraints are preserved.
