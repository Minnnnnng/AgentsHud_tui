# ADR 0001: Add a read-only board view

## Status

Accepted

## Context

The list view is useful for detailed navigation, but it is harder to scan the overall state of many agents. A board view can show status distribution and project grouping more clearly.

## Decision

Add a second read-only view:

1. Toggle with `v`.
2. Group agents by status lane:
   - `Working`: `working` + `blocked`
   - `Other`: `error` + `unknown`
   - `Done`
   - `Idle`
3. Group each lane by project folder.
4. Keep each expanded lane header as `icon State (count)`.
5. Use a separator below each lane header:
   - `====` and lane color for the active lane
   - gray `----` for inactive lanes
6. Use cards that contain:
   - agent icon + name
   - title, at most two lines
   - the current spinner frame for working agents
   - a rounded `Blocked` capsule for blocked agents
   - `ERR` and `UNK` markers for other exceptional states
7. Do not repeat project folder, branch, or branch-change data inside cards. Show branch and change count once below the last card in each project group.
8. Do not render a host-tab row in board mode.
9. Dynamically expand up to the number of lanes allowed by terminal width. When four lanes fit, expand all four lanes and distribute extra width to the cards. Otherwise, the active lane stays expanded, remaining slots are used only for lanes with agents, and empty lanes are not expanded merely to fill available width.
10. Keep the board read-only; agent state is sourced from Rex and never mutated by the UI.
11. Do not introduce a GUI framework, an async runtime, or persistent high-frequency timers.

## Consequences

- Wide terminals show all four lanes.
- Narrow terminals keep one or more full lanes and collapse the remaining lanes to compact status indicators.
- The minimum layout shows one full card lane and three compact lane indicators.
- The existing list view remains the default.
- Existing performance and single-threaded constraints are preserved.
