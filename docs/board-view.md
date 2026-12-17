# Board View

## Goal

Add a read-only board view that groups agents into four status lanes:

- `Working`: `working` + `blocked`
- `Other`: `error` + `unknown`
- `Done`
- `Idle`

Each lane is further grouped by project folder. Cards are square-ish and always show:

- agent icon + agent name
- project folder name
- agent title, at most two lines

The board is read-only. Agent state comes from Rex; the UI never mutates state.

## Keyboard

- `v`: toggle list / board
- `j` / `k`: move within the current board lane
- `h` / `l`: move between board lanes in wide layout
- `Tab` / `Shift+Tab`: page board lanes in narrow layout
- `[` / `]`: switch host
- `/`: search
- `Enter`: jump to selected agent
- `q`: quit

In board mode, `Tab` and `Shift+Tab` page lanes, not hosts.

## Card contents

Cards use a compact square layout:

```text
+----------------------------+
| [C] codex                42% |
| [F] AgentsHud_tui ±3       |
| Add board view and nav     |
| without perf regressions   |
+----------------------------+
```

- `42%`, `BLK`, `ERR`, `UNK`, `DONE`, `IDLE` are state markers.
- Blocked cards stay in the `Working` lane but keep a `BLK` marker.
- `±N` is shown only when width allows.

## Wide layout example

```text
rex agents · board · host: all · page 1/1 · [v] list
--------------------------------------------------------------------------------

WORKING 3                       OTHER 2                         DONE 2                          IDLE 1
AgentsHud_tui ±3                AgentsHud_tui ±3                scripts ±1                      dotfiles ±2
+----------------------------+  +----------------------------+  +----------------------------+  +----------------------------+
| [C] codex                42% |  | [K] claude               ERR |  | [S] crush               DONE |  | [A] aider               IDLE |
| [F] AgentsHud_tui ±3       |  | [F] AgentsHud_tui ±3       |  | [F] scripts ±1             |  | [F] dotfiles ±2            |
| Add board view and nav     |  | Failed to read pane        |  | Board sketch reviewed      |  | Waiting for next task      |
| without perf regressions   |  | metadata from socket       |  |                            |  |                            |
+----------------------------+  +----------------------------+  +----------------------------+  +----------------------------+
+----------------------------+  dotfiles ±2                     AgentsHud_tui ±3
| [P] pi                   BLK |  +----------------------------+  +----------------------------+
| [F] AgentsHud_tui ±3       |  | [O] opencode             UNK |  | [G] gemini              DONE |
| Waiting on user approval   |  | [F] dotfiles ±2            |  | [F] AgentsHud_tui ±3       |
| for deploy key             |  | Status not reported        |  | Spec draft updated         |
+----------------------------+  | by this agent              |  |                            |
scripts ±1                      +----------------------------+  +----------------------------+
+----------------------------+
| [Y] agy                  71% |
| [F] scripts ±1             |
| Refactor IPC handshake     |
| and retry backoff          |
+----------------------------+
```

## Narrow layout example

```text
rex agents · board · host: all · page 1/4 · [v] list
--------------------------------------------------------------------------------

BOARD  1/4
WORKING 3

AgentsHud_tui ±3
+----------------------------+
| [C] codex                42% |
| [F] AgentsHud_tui ±3       |
| Add board view and nav     |
| without perf regressions   |
+----------------------------+
+----------------------------+
| [P] pi                   BLK |
| [F] AgentsHud_tui ±3       |
| Waiting on user approval   |
| for deploy key             |
+----------------------------+

scripts ±1
+----------------------------+
| [Y] agy                  71% |
| [F] scripts ±1             |
| Refactor IPC handshake     |
| and retry backoff          |
+----------------------------+
```

Narrow mode shows one lane at a time:

- page 1: `Working`
- page 2: `Other`
- page 3: `Done`
- page 4: `Idle`

## Project grouping

- Lanes are grouped by project folder.
- No vertical guide line is used.
- `±N` is displayed only when the card has enough width.
- `±0` is omitted.
- If the folder name is too long, the folder name is truncated and `±N` is hidden.

## Performance

- Board rendering is manual and allocation-light.
- No new persistent timer is introduced.
- Spinner still runs only while at least one agent is working.
- No subprocess is called from the render path.
