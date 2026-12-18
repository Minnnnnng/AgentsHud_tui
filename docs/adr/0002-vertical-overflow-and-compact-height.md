# ADR 0002: Vertical Overflow Scrolling and Extreme-Height Compact Mode

## Status

Proposed

## Context

Both `list` and `board` views currently slice the rendered body using a naive `start = selected + 1 - available` offset where `selected` is the first line of a 4-line card. When agents exceed the available terminal height or when the terminal is very short:

1. The selected 4-line card is clipped at the bottom edge of the viewport (only its first line is guaranteed visible).
2. Scrolling back up snaps directly to line `0` once `selected < available` instead of maintaining a smooth viewport offset.
3. In `board` view, lane headers and separators are part of the scrollable body, so they scroll off-screen, and all columns share a single scroll offset.
4. At extreme terminal heights (e.g., `available < 6` lines, or `height <= 7` with search open), 4-line cards and the 3-line search box cannot fit meaningfully, and `render_board` does not clamp minimum height.
5. Users have no visual indicator when agents overflow above or below the viewport.

## Decision

1. **Card-level smooth scrolling**: Maintain viewport scroll offsets per view/column so the entire selected card (and, when selecting a group's first agent in `list`, its group header context) stays within the viewport without clipping.
2. **Sticky lane headers and independent column scrolling in Board**: Render each lane's header and separator above the scrollable column body so they remain pinned. Each expanded column clips and scrolls independently; the active lane follows the selected card while inactive lanes stay at their top (or independent scroll position).
3. **Automatic compact single-line mode at extreme heights**: When body `available < 6` lines (or cannot fit one full card with context), automatically switch `list` and `board` cards to a 1-line compact format (status icon + tool/title + selection highlight), omitting blank lines and project footers. At extreme heights (`height <= 7` with search active), collapse the 3-line bordered search box into a 1-line search bar.
4. **Adaptive overflow indicators**: Show `↑ N more` / `↓ N more` (abbreviated to column width in `board`) when rows overflow above or below. When `available <= 3` lines, replace indicator rows with a compact `selected/total` position badge on the right so precious vertical space is preserved for agents.
5. **Zero-idle-burn compliance**: All scroll offsets and compact layouts are computed synchronously during render/input handling with no new timers, threads, or allocations in hot paths.

## Consequences

- Full 4-line cards are never half-clipped during normal scrolling.
- Both `list` and `board` remain usable down to extreme terminal heights (e.g. 6 rows).
- `board` lane headers remain visible regardless of how many agents are in a lane.
- Existing keyboard shortcuts and single-threaded rendering invariants are preserved.
