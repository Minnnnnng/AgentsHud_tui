# Board View

## Goal

Add a read-only board view that groups agents into four status lanes:

- `Working`: `working` + `blocked`
- `Other`: `error` + `unknown`
- `Done`
- `Idle`

Each lane is grouped by project folder. The board is read-only; agent state comes from Rex and is never mutated by the UI.

## Keyboard

- `v`: toggle list / board
- `j` / `k`: move within the current lane
- `h` / `l`: move between lanes
- `Tab` / `Shift+Tab`: move lane focus and expand a collapsed lane
- `[` / `]`: switch host
- `/`: search
- `Enter`: jump to the selected agent
- `q`: quit

Board mode does not render a host-tab row. `Tab` and `Shift+Tab` control board lanes, not hosts.

The startup view is configured by `[ui].default_view` in `settings.toml`; supported values are `list` and `board`, with `list` as the fallback.

## Lane headers and separators

Every expanded lane keeps a status header in this form:

```text
w Working (2)
============================
```

- The status icon is shown before the status name.
- The agent count is shown in parentheses.
- The active lane uses `====` and uses the same color as the status name.
- Inactive expanded lanes use gray `----`.
- Collapsed lanes show only the status icon and count, for example:

```text
v (2)
------
```

## Card contents

Cards contain:

- agent icon + agent name
- title, wrapped to at most two lines
- state indicators in the top-right corner:
  - the current spinner frame for `working`
  - a rounded `Blocked` capsule for `blocked`
  - `ERR` for error
  - `UNK` for unknown

Cards do not repeat the project folder, branch, or branch changes. Each project group shows its branch and change count once, below the last card in that group.

A long title is truncated on the second line with `…`.

Non-selected cards use the same neutral gray border. Only the selected card uses the highlight border.

## Layout

Card width is at least 30 columns. Expanded lanes are separated by two spaces.

The renderer chooses how many lanes can be fully expanded from the terminal width:

- 4 expanded lanes require at least 126 columns.
- 3 expanded lanes plus 1 collapsed lane require 102 columns.
- 2 expanded lanes plus 2 collapsed lanes require 78 columns.
- 1 expanded lane plus 3 collapsed lanes require 54 columns.

When the terminal is wide enough for four lanes, all four lanes expand, including lanes with zero agents. Extra width is divided evenly among the four cards, so cards grow beyond the 30-column minimum.

When fewer than four lanes fit, the active lane always stays expanded. Remaining expansion slots are used only for lanes that contain agents; lanes with no agents collapse first and are not expanded merely to fill available width. The layout otherwise prefers the right neighbor, and then the left neighbor.

## Two expanded and two collapsed lanes

```text
w Working (2)                 ! Other (1)                 v (1)     - (1)
============================  --------------------------  ------    ------

 > AgentsHud_tui ±3           > dotfiles ±2

 +--------------------------+ +--------------------------+
 | C codex                   | | K claude           ERR |
 | Add board view and nav     | | Failed to read pane     |
 | without perf regressions   | | metadata from socket    |
 +--------------------------+ +--------------------------+
 | P pi                 BLK | | O opencode         UNK |
 | Waiting on user approval | | Status not reported      |
 | for deploy key…          | +--------------------------+
 +--------------------------+
 ⎇ main ±3                  ⎇ main ±2
```

## Project grouping

- Lanes are grouped by project folder.
- No vertical guide line is used.
- Local project headers show the folder icon and folder name.
- Remote project headers use the same host icon as list mode; local projects keep the folder icon.
- The branch and change count are shown once below the last card in each Git project group.
- Projects without a branch or outside a Git repository keep a blank footer line so cards remain aligned.
- `±N` and its number use the same color.
- If the branch is too long, the branch is truncated first; the change count remains visible.
- If the folder name is too long, the folder name is truncated.

## Performance

- Board rendering is manual and allocation-light.
- No new persistent timer is introduced.
- Spinner still runs only while at least one agent is working.
- No subprocess is called from the render path.
