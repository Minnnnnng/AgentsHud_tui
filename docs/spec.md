# Rex Agents TUI — Rust 重写技术规格说明书 (Spec)

> 状态：Draft（已通过需求对齐）
> 目标：在 100% 保留现有终端交互、配置与核心功能的前提下，将 `rex-agents-tui` 重写为极低内存与零空转的 Rust 原生应用，并优先直连 Rex Server 本地 IPC 以消除常驻 `rex` 子进程开销。

---

## 1. 背景与性能目标 (Goals & Non-Goals)

### 1.1 问题背景
当前 Go 实现（`Bubble Tea v2 + Lipgloss v2 + Ultraviolet`）在 30s 空闲态下的实测基线为：
- **Go 主进程**：RSS ~14.8–16.1 MB，CPU ~0.5%–0.7%。
- **常驻 `rex events` 子进程**：RSS ~38.7–39.8 MB。
- **合计常驻内存**：~54–56 MB。

核心瓶颈在于：
1. Go 运行时 + GC 堆余量 + Bubble Tea v2 全屏双缓冲框架本身占用 ~15 MB。
2. 常驻派生 `rex events --all --json` 子进程引入 ~39 MB 固定基线 RSS。

### 1.2 硬性性能目标 (SLO)
| 指标 | 直连 IPC 模式（默认） | CLI 回退模式 |
| --- | --- | --- |
| 常驻总 RSS（空闲态） | **≤ 3 MB** | 主进程 **≤ 3 MB** |
| 30s 空闲平均 CPU | **< 0.2% 单核** | **< 0.3% 单核** |
| 键盘交互响应延迟 | **< 5 ms** | **< 5 ms** |
| 无 `working` agent 时的定时器 | **0 个高频 Tick** | **0 个高频 Tick** |

### 1.3 范围与非目标 (Scope & Non-Goals)
- **包含**：
  - 全功能交互式 TUI（本地 + 远端主机监控、分组列表、实时搜索过滤、Host Tab 切换、Jump 跳转）。
  - 优先直连 Rex 本地 Unix Socket/IPC，不可达或远端场景自动回退 `rex` CLI。
  - 100% 兼容 `~/.config/agentsHud/settings.toml`（及 `XDG_CONFIG_HOME`）。
  - 100% 复用现有快捷键、Nerd Font 图标与 `--no-icons` 纯字符模式。
  - 保留本地 `agy` 标题读取（`lsof` + `sqlite3`）与 `git` 分支/变更数展示。
- **不包含（Non-Goals）**：
  - `--statusline` 单行模式本次不纳入核心必选范围（后续如有需要可作为独立子命令或特性追加）。

---

## 2. 领域模型 (Domain Model)

### 2.1 核心实体

#### `Host`
| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `id` | `String` | 稳定标识：`"local"` 或远端 host label |
| `label` | `String` | 展示名称（本地取 hostname 去掉 `.local` 后缀） |
| `server` | `Option<String>` | `None` 表示本地；`Some(label)` 表示远端（对应 `rex -S`） |
| `local` | `bool` | 是否本地服务器 |
| `status` | `HostStatus` | `Online` / `Connecting` / `Offline` |
| `error` | `Option<String>` | 最近一次连接/采集错误信息 |

#### `Agent`
| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `id` | `String` | `{host_id}\|{session_id}\|{block_id}` |
| `host_id` / `host_label` / `local` | `String / bool` | 归属主机信息 |
| `session_id` / `session_label` | `String` | Rex 会话标识与展示名 |
| `window_id` / `window_label` | `String` | Rex 窗口标识与展示名 |
| `block_id` / `block_label` | `String` | Rex 终端块标识与展示名 |
| `project` | `String` | `cwd` 末级目录名，缺失时回退 `session_label` |
| `context` | `String` | 非默认窗口名（排除 `Window <6+hex>`），否则为非本机名的 `session_label` |
| `branch` / `branch_changes` | `String / usize` | Git 当前分支与工作区变更行数 |
| `agent` | `String` | 规范化 Agent 名（如 `pi`, `agy`, `claude`, `codex`, `opencode`, `amp`, `aider`, `gemini`, `crush`） |
| `title` | `String` | 优先级：`block.label`（非 `"shell"`）> 本地 `agy` DB 标题 > `terminal_title` > `program_status.title` > `agent` |
| `state` | `AgentState` | `Blocked` / `Error` / `Done` / `Working` / `Idle` / `Unknown` |
| `kind` / `progress` / `msg` | `String / Option<i32> / String` | 状态类型、进度百分比（四舍五入）、状态提示消息 |
| `updated_at` | `String` | 状态更新时间（用于同优先级排序） |
| `is_current` | `bool` | 本地当前活跃窗口的聚焦块标记（`here`） |

### 2.2 状态优先级与排序规则
1. 状态优先级：`blocked (1) > error (2) > done (3) > working (4) > idle (5) > unknown (6)`。
2. 同优先级：按 `updated_at` 字符串降序。
3. 仍相同：本地主机优先（`local == true`），其次按 Rex 遍历序 `(session_idx, window_idx, block_idx)` 升序。

### 2.3 视图分组树
List 模式的项目图标使用 Board 规范中的文件夹图标 `\u{f07c}`；纯文本模式使用 `>`。
```text
Host (多主机或非 Online 时显示 Header，Host 间显示分割线)
 └── Session (session_label)
      └── Project (project + git branch + changes)
           └── Agent Card (3 行，Blocked/Error 且有 msg 时 4 行)
```

### 2.4 Board 视图
- `v` 在列表与 Board 之间切换，默认仍为列表视图。
- Board 为只读展示，不提供拖拽或状态修改。
- 状态列固定为：
  1. `Working`：`working` + `blocked`
  2. `Other`：`error` + `unknown`
  3. `Done`
  4. `Idle`
- 每个展开列保留状态标题行，格式为 `icon State (count)`。
- 展开列标题下方使用分隔线；当前列使用 `====` 和状态同色，非当前列使用灰色 `----`。
- 每列内部按项目文件夹分组；本机项目头显示 Board 文件夹图标，远端 host 项目头显示与 List 一致的 host 图标。
- 卡片包含：
  - 智能体 icon + 名称
  - 标题，最多两行，超长以 `…` 截断
  - 右上角状态：`working` 显示当前 spinner，`blocked` 显示圆角 `Blocked` 胶囊，`error` 显示 `ERR`，`unknown` 显示 `UNK`
- 卡片不重复显示文件夹名、branch 或 branch changes。
- Git 项目组在最后一张卡片下面显示一次 branch 和变化量；`±` 与数字同色。
- 没有 branch 或不在 Git 仓库内的项目组不显示 branch 和变化量，但保留一行空白以维持卡片对齐。
- 分支名过长时优先截断分支名，完整保留变化量。
- 非选中卡片统一使用灰色边框，选中卡片使用高亮边框。
- Board 模式不渲染第二行 host tabs；`Tab` / `Shift+Tab` 用于切换 lane 焦点，`[` / `]` 用于 host 切换。
- 布局按卡片最小宽度和间隔动态计算：
  - 4 个展开列：至少 126 列；宽度足够时四个状态列全部展开，空列也不折叠
  - 宽度超过 126 列时，多余宽度平均分配给四张卡片，卡片宽度可超过 30 列
  - 3 个展开列 + 1 个折叠列：102 列
  - 2 个展开列 + 2 个折叠列：78 列
  - 1 个展开列 + 3 个折叠列：54 列
- 折叠列显示为 `icon (count)`，焦点切到折叠列时展开该列并折叠其他列。
- 宽度不足 4 列时，当前焦点列始终展开；其余展开位只分配给有 agent 的列，没有 agent 的列优先折叠，不会为了填满可用宽度而展开空列。


---

## 3. 系统架构与技术选型 (Architecture)

### 3.1 技术栈与内存纪律
为将 RSS 死守在 **≤ 3 MB**、二进制体积控制在 **< 2 MB**：
- **零重型框架**：
  - **不使用** `tokio` 多线程运行时或 `ratatui` + 重型终端抽象层；
  - 采用 **单线程事件循环**（macOS `kqueue` / POSIX `poll` 或极简 `polling` crate）+ 直接操作 `termios` 进入 raw mode + 自研流式 ANSI 缓冲渲染器（`BufWriter<Stdout>`）。
- **核心 Crate 约束**：
  - JSON 解析：`serde` + `serde_json`（仅用于具名结构体，禁止 `serde_json::Value` 解析高频事件流）。
  - TOML 解析：轻量级 `toml` 或手写极简 `[agents]` KV 解析器（仅在启动时读取一次 `settings.toml`）。
  - 终端宽度与布局：仅保留轻量化 ASCII + CJK/Emoji 宽度计算（`unicode-width`），避免引入多套冗余码点表。

### 3.2 Rex 通信层：`RexTransport`（IPC 优先 + CLI 回退）

```text
                ┌──────────────────────────┐
                │      RexTransport        │
                └────────────┬─────────────┘
                             │
          ┌──────────────────┴──────────────────┐
          ▼                                     ▼
┌───────────────────┐                 ┌───────────────────┐
│DirectIpcTransport │  失败/不支持/远端 │CliFallbackTransport│
│(Local Unix Socket)│ ──────────────► │  (rex CLI + Lua)  │
└───────────────────┘                 └───────────────────┘
```

1. **DirectIpcTransport（本地优先）**：
   - 自动发现本地 Rex Server Unix Domain Socket 路径；
   - 复用单一长连接或按需短连接执行 `session.list`、`session.attach`、`block.method`（`process` / `program_status` / `title`）、`session.detach`；
   - 事件订阅通道直接通过同一 IPC 协议监听事件流，**彻底消除常驻 `rex events` 进程（立省 ~39 MB）**。
2. **CliFallbackTransport（自动回退）**：
   - 触发条件：本地 Socket 不可用、协议握手失败、用户显式传入 `--cli-only`，或**远端主机采集/跳转（`-S <host>`）**；
   - 二进制查找顺序：`REX_BIN` 环境变量 > `PATH` > `/opt/homebrew/bin/rex` > `/usr/local/bin/rex` > `~/.local/bin/rex` > Rex Server.app 内置路径；
   - 采集仍通过内嵌 `collect.lua` 单进程批量完成；
   - 支持 `--no-events` 参数：在 CLI 回退模式下跳过常驻 `rex events` 子进程，仅靠 `--interval` 定时采集，可将常驻总 RSS 压回 **≤ 3 MB**。

### 3.3 事件驱动与零空转调度
- **事件防抖**：收到 Rex 事件流通知后，先使用具名结构体过滤：
  - 忽略空类型或 `client_*` 前缀事件；
  - `session_event` 内层为 `client_*` 时忽略；
  - `block_event` 中 `name` 属于 `{size_changed, selection_copied, clipboard_written, ports_changed, url_clicked, bell, title_changed, modes_changed}` 时忽略；
  - 有效事件合并至 **150 ms** 防抖窗口，窗口到期触发本地采集。
- **单飞锁与退避**：每个 `Host` 维护 `inflight` 与 `pending` 标志，禁止并发堆叠采集；远端冷启动超时 `15s`、常规 `6s`、本地 `4s`；连续失败 ≥ 2 次（本地 ≥ 1 次）标记为 `Offline` 并按指数退避或等待兜底周期。
- **按需动画定时器**：
  - 仅当当前至少存在一个 `AgentState::Working` 时才启用 `100 ms` spinner 定时器；
  - `notice` 过期使用一次性精确定时器（带递增 `notice_seq` 防止旧定时器误清新提示）。
- **脏标记渲染**：维护 `dirty: bool`，仅当数据、选中索引、过滤词、终端尺寸或有效 spinner 帧变更时重绘终端。

### 3.4 外部元数据与缓存策略
1. **`git` 状态缓存**：
   - 按 `cwd` 缓存 `(branch, changes, head_mtime, checked_at)`，TTL 为 **3s**；
   - 命中 TTL 且 `.git/HEAD` `mtime` 未变时零子进程返回；仅 `.git/HEAD` 未变时跳过 `git symbolic-ref`，只执行 `git status --porcelain`；所有外部命令附带 **2s 超时**。
2. **本地 `agy` 标题缓存**：
   - 启动时懒解析一次 `HOME`、`presence` symlink、`lsof` 与 `sqlite3` 路径；
   - 缓存 `pid -> conversation_id`（进程存活期间 lock 文件不变）；
   - 缓存 `conversation_id -> (db_mtime, title)`，仅当 `conversation_summaries.db` `mtime` 变化时才调用 `sqlite3 -readonly` 查询。
3. **本地 `ComputerName` 懒加载**：
   - `scutil --get ComputerName` 仅在首次执行 `Jump` 解析本地 Rex.app client 时执行并缓存。

---

## 4. CLI、配置与交互规范 (Interface & Compatibility)

### 4.1 命令行参数
| 参数 | 默认值 | 说明 |
| --- | --- | --- |
| `--no-remote` | `false` | 仅监控本地 Rex Server |
| `--interval <dur>` | `5s` | 兜底刷新周期（支持 `5s`, `500ms` 等） |
| `--no-icons` | `false` | 使用纯字符替代 Nerd Font 图标 |
| `--no-events` | `false` | 禁用事件流订阅，仅按 `--interval` 轮询 |
| `--cli-only` | `false` | 强制跳过本地 IPC 直连，全部使用 `rex` CLI |

### 4.2 配置文件兼容
- 路径：`$XDG_CONFIG_HOME/agentsHud/settings.toml`，默认 `~/.config/agentsHud/settings.toml`。
- 行为：文件不存在时自动创建父目录（`0755`）并以 `0600` 写入完整内置 `[agents]` 与 `[ui]` 默认配置；文件已存在时**绝不覆盖**。
- `[agents]` 支持两种 value：
  - 新语法 inline table：`进程名/应用名 = { name = "canonical agent name", icon = "Nerd Font icon" }`；`icon` 可省略，省略时使用小机器人兜底图标。
  - 兼容旧字符串语法：`进程名/应用名 = "canonical agent name"`。
- 读取后与内置白名单合并覆盖（进程名转小写并去除前导 `-`）。同一 canonical agent 配置不同 icon 时启动报错；未配置 icon 的 agent 使用小机器人兜底图标 `󰚩`；`icon = ""` 表示在图标模式下不显示该 agent 图标。
- `[ui].default_view` 支持 `list` / `board`，缺省或空值按 `list` 处理，非法值启动时报错。
- `--no-icons` 完全忽略 icon 配置，并使用纯文本图标。

### 4.3 快捷键映射
| 按键 | 行为 |
| --- | --- |
| `j` / `k` / `↓` / `↑` | 在列表或搜索结果中上下移动选中项（自动限位） |
| `g` / `G` | 跳转至首个 / 最后一个可见 agent；搜索框有焦点时作为普通字符输入 |
| `/` | 列表模式下聚焦搜索框；搜索结果模式下重新聚焦搜索框；搜索框内作为普通字符输入 |
| `Enter` | 搜索框内提交搜索：有结果时聚焦第一条结果，无结果时保持搜索框焦点；搜索结果内跳转到选中 agent 所在 pane |
| `Tab` / `Shift+Tab` / `]` / `[` | 切换 Host Tab；每个 tab 显示各自当前 agent 数量，如 `All(2)`、`laptop(1)` |；`Tab` / `Shift+Tab` 在搜索输入与结果模式下同样生效，`]` / `[` 在搜索框内作为普通字符输入 |
| `r` | 立即刷新所有已启用主机；搜索框内作为普通字符输入 |
| `Ctrl+U` | 清空当前搜索词 |
| `Esc` | 清空搜索词并退出搜索模式 |
| `q` / `Ctrl+C` | 退出并恢复终端模式；搜索框内 `q` 作为普通字符输入 |

搜索结果模式下搜索框保持可见但失去焦点；无匹配结果时显示横向居中的白色猫猫 404 empty 提示。猫眼与猫尾按给定两帧每 500ms 交替，下方随机显示十条程序员幽默语句之一；每次进入 empty 搜索时随机一次，停留期间保持不变。该动画定时器仅在 empty 搜索态激活，退出后立即停止。

### 4.4 Jump 跳转链路
1. 调用 `session.focus_block`（本地优先走 IPC，远端走 `rex -S <host>`，超时 8s）。
2. macOS 下执行 `open -a Rex`。
3. 解析 `Rex.app` 客户端 ID（远端/本地按 `ComputerName` 与传输类型匹配），执行 `rex -C <client_id> do session.select session_id=… window_id=…`。
4. 若返回 Remote Control 拒绝错误，在底部 notice 栏提示 `Enable Remote Control in Rex Settings → General`（6s 自动消失）。

---

## 5. 实施路线与验收标准 (Milestones & Verification)

### 5.1 分阶段里程碑
1. **M1 — 领域层与采集/缓存内核**：完成 `Host`/`Agent` 模型、`settings.toml` 读写、进程白名单匹配、`git`/`agy` 缓存、`CliFallbackTransport` 与单元测试。
2. **M2 — 极简 ANSI TUI 与事件循环**：完成 raw mode、`kqueue`/`poll` 单线程循环、按需 spinner、脏渲染、快捷键与 Jump 链路，达成 **主进程 RSS ≤ 3 MB**。
3. **M3 — 本地 Rex IPC 直连**：对接 Rex Server 本地 Unix Socket 协议实现 `DirectIpcTransport` 与事件流直连，达成 **总 RSS ≤ 3 MB** 与自动 CLI 回退。

### 5.2 验收门禁
- **内存与 CPU 实测**：在无 `working` agent 场景下采样 30s，直连模式总 RSS ≤ 3 MB、平均单核 CPU < 0.2%。
- **功能回归**：`settings.toml` 解析、排序优先级、搜索过滤、Host Tab 切换、Nerd Font/`--no-icons` 切换及本地/远端 Jump 行为与现有 Go 版本完全一致。
- **回退验证**：模拟本地 Socket 不可用或传入 `--cli-only` 时，无缝切换至 `rex` CLI 采集与跳转。
