# Vertical Overflow and Extreme-Height Handling

## Goal

Ensure both `list` and `board` views handle arbitrary agent counts and extreme terminal heights cleanly—without clipping selected cards, losing lane headers, or becoming unusable on short terminals—while preserving the zero-idle-burn, single-threaded rendering model.

---

## 1. Domain & Viewport Model

### Scroll & Viewport State

Rather than deriving `start` statelessly from `selected_line` on every frame (which clips 4-line cards and snaps on upward movement), the UI tracks viewport scroll offsets in `App` (or resets them on view/lane/host/query changes):

- **List view**: `list_scroll: usize` (row offset in the rendered `list` body, or item-aligned row offset).
- **Board view**: per-lane scroll offsets `[usize; BOARD_LANE_COUNT]` (or active lane scroll offset + `0` default for inactive lanes).

On each render:
1. Build the layout items with their row spans `[start_row, end_row)` and optional `context_start_row` (the start of the immediately preceding session/project header when the agent is the first in its group).
2. Adjust `scroll` minimally so that the selected card's full span `[selected_start, selected_end)` fits within `[scroll, scroll + content_height)`:
   - If `target_start < scroll`, scroll up to `target_start` (using `context_start_row` if `selected_end - context_start_row <= content_height`).
   - If `selected_end > scroll + content_height`, scroll down to `selected_end - content_height`.
   - Clamp `scroll` to `max_scroll = total_rows.saturating_sub(content_height)`.

---

## 2. Board View: Sticky Headers & Independent Column Scrolling

### Structural Split

In `src/layout.rs`, `render_board` separates each `BoardColumnRender` into two parts:

1. **Pinned Header (2 rows, never scrolled)**:
   - Row 0: `board_lane_header` (`w Working (N)` / collapsed `w (N)`)
   - Row 1: `board_lane_separator` (`====` for active lane, `----` for inactive)
2. **Scrollable Column Body (`available` rows)**:
   - Project headers, agent cards, project footers (or `No agents`).
   - Each expanded column slices and pads its own body independently to `available` rows.
   - The **active lane** scrolls to keep `selected_agent` fully visible.
   - **Inactive expanded lanes** remain at their own scroll offset (default `0`, top of column) and display their own bottom overflow indicator if their content exceeds `available`.

### Minimum Height Guard

`render_board` clamps `height` consistently with `render` (e.g., `height.max(6)`) and ensures `footer_lines` are never truncated off the bottom when `height` is tight.

---

## 3. List View: Context-Aware Card Scrolling

- `list` view does **not** add an extra sticky group header row (preserving every vertical row for cards).
- Instead, each agent card tracks:
  - `card_span`: `[start_row, end_row)` (4 rows in normal mode, 1 row in compact mode).
  - `group_context_start`: if this agent is the first agent under a `project_line` (or `session` / `host_header`), the row where that header block starts.
- When scrolling up to the first agent of a group (or when `selected_end - group_context_start <= content_height`), the viewport aligns to `group_context_start` so the user sees which project/session the card belongs to.

---

## 4. Extreme-Height Compact Mode

### Trigger Threshold

Let `available` be the body rows remaining after `header_lines` (plus pinned 2-row lane headers in `board`) and `footer_lines`.

- **Compact card mode** activates automatically when:
  - `available < 6` (cannot comfortably fit a 4-line card + group header / indicator), OR
  - In `board` / `list`, a single full card + its minimum group header exceeds `available`.
- **Compact search bar** activates automatically when:
  - `app.search_active()` and `height <= 7`.
  - The 3-line rounded search box (`╭─╮` / `│ / query │` / `╰─╯`) collapses into a single-line input bar: ` / query▏`.

### Compact Single-Line Card Format

- **List view (1 row per agent)**:
  - Format: ` [>] <state_icon> <tool_or_agent> · <title> [marker]`
  - Selected row uses highlight styling / leading marker; blank spacing lines and `project_footer` are omitted so more agents fit on screen.
- **Board view (1 row per agent)**:
  - Format: `<state_icon> <title_truncated> [marker]` within `column.width`, with highlight styling on the selected row.
  - Blank separator lines and `board_project_footer` are omitted in compact mode; `board_project_header` remains 1 compact line.

---

## 5. Overflow & Position Indicators

### Standard Height (`available >= 4`)

When a scrollable region (the `list` body or an expanded `board` column) has hidden rows above or below the visible window:

- **Top overflow**: Reserve 1 row at the top of the body for `↑ N more` (or `▲ N` in narrow board columns), only when `scroll > 0`.
- **Bottom overflow**: Reserve 1 row at the bottom of the body for `↓ N more` (or `▼ N` in narrow board columns), only when `scroll + content_height < total_rows`.
- When there is no overflow in a direction, **0 rows** are reserved for that indicator.

### Ultra-Tight Height (`available <= 3`)

When `available <= 3` rows, reserving top/bottom indicator rows would consume almost the entire body. Instead:

- Do **not** render `↑` / `↓` indicator rows inside the body.
- Render a compact position badge `selected/total` (e.g., `3/12`) on the right side of the header or lane header so the user always knows their position and total count.

---

## 6. Performance & Invariants

- **Zero idle burn**: No new timers, background threads, or polling ticks.
- **Allocation-light**: Reuse existing formatting helpers (`truncate_line`, `truncate_title`, `pad_to_width`); avoid `serde_json::Value` or subprocess calls in `layout.rs` and `app.rs`.
- **Test coverage**: Add unit tests in `src/layout.rs` and `src/app.rs` covering:
  - Full 4-line card visibility at the bottom/top of a scrolled `list` and `board` viewport.
  - Sticky lane headers and independent column scrolling in `board`.
  - Automatic compact single-line cards at `height = 6..10` (with and without search active).
  - `↑ N more` / `↓ N more` indicators (`available >= 4`) and `selected/total` fallback (`available <= 3`).
