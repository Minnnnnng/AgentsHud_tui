# AGENTS.md — `rex-agents-tui` 性能与开发刚性准则

本项目是面向终端的高频监控与交互工具（含常驻 TUI 与 `--statusline` 单次执行模式），对**内存占用（RSS / Heap）**与 **CPU / 功耗（空转率、子进程派生、GC 压力）**极其敏感。所有后续开发与重构必须严格遵守以下刚性准则。

---

## 1. 刚性性能准则（Hard Rules）

### 1.1 零空转原则（Zero-Idle-Burn）
- **禁止无条件高频 Tick**：任何 `100ms` 级别的动画/刷新定时器（如 spinner）**必须按需启停**——仅当存在 `working` 状态的 agent 时才调度；通知（notice）过期必须使用一次性 `tea.Tick` 精确定时，严禁挂靠高频轮询。
- **空屏/无变化不重绘**：`View()` / `render()` 不得在数据、选中项、窗口尺寸和可见动画帧均未变化时重复构造完整 UI 字符串树。
- **事件驱动优先，防抖与退避不可绕过**：本地状态刷新依赖 `rex events --all --json` + 防抖；每个 host 必须维持 `inflight` 单飞锁，离线/超时主机必须有退避策略，禁止并发堆叠采集请求。

### 1.2 子进程与外部命令克制（Subprocess Discipline）
- **禁止在热路径无缓存派生子进程**：`ResolveAgents`、`View` 等高频路径中，禁止对同一目标无条件执行 `git`、`lsof`、`sqlite3`、`scutil` 等外部命令：
  - `git` 状态（branch / porcelain）必须基于目录/索引变更（如 `.git/HEAD`、`.git/index` 的 `mtime` 或 TTL）做缓存，避免每次事件防抖都全量扫盘。
  - `lsof` + `sqlite3`（如 `localAgyTitle`）必须缓存 `LookPath` 结果及 `pid -> conversation_id` 映射（进程生命周期内 lock 文件不变），并仅在 DB 文件 `mtime` 变化时查询。
  - 仅交互阶段需要的元数据（如 `Jump` 才用到的 `scutil --get ComputerName`）必须通过 `sync.Once` 懒加载，禁止拖累 `--statusline` 启动与常驻内存。
- **所有外部命令必须受控**：必须传入 `context.Context` 超时与 `WaitDelay`，禁止在 UI 渲染函数内直接调用 `exec.Command`。
- **保持批量 IPC**：继续使用单进程 `collect.lua` 批量采集会话/窗口/块信息，禁止退化为 N+1 次 `rex` CLI 调用。

### 1.3 热路径低分配与 GC 控制（Low-Allocation & GC Discipline）
- **流式/高频 JSON 禁止 `map[string]any`**：`events.go` 等事件流解析必须使用最小化具名结构体或字节前缀快速过滤，禁止每条事件都反序列化为 `map[string]any`。
- **避免渲染期重复构建与字符串拼接爆炸**：
  - `buildItems()` 每帧最多构建一次，禁止因边界修正（如 `sel >= total`）在同一帧内全量重建两次。
  - `filterAgents()` 禁止在循环内每帧分配 `[]string` 并 `strings.Join` + `strings.ToLower`；应预计算小写检索键或在匹配时逐字段零分配比对。
  - 复用缓冲区：`rex.CLI.RunFor` 等高频字节流收集优先使用 `sync.Pool` 复用 `bytes.Buffer`；字符串构造优先使用预估容量的 `strings.Builder`。
- **零分配细节**：字节切片与字面量比较优先使用 `string(b) == "{}"`（Go 编译器优化为零分配），避免 `bytes.Equal(b, []byte("{}"))`；优先使用切片/前缀扫描替代简单的 `regexp`。

### 1.4 依赖与二进制体积约束（Footprint Discipline）
- **严禁引入 CGo 依赖**：不得为替代外部 CLI（如 `sqlite3`）而引入 CGo 库，保持纯 Go 编译、低 RSS 基线与 `--statusline` 毫秒级冷启动。
- **审慎引入新第三方库**：新增依赖前必须评估其对二进制体积与常驻内存的影响，能用标准库解决的不引入外部包。

---

## 2. 验证与门禁（Mandatory Checks）

任何涉及 `internal/agents/`（采集、事件、解析）或 `internal/ui/`（状态更新、列表渲染）的改动，提交前必须通过以下检查：

1. **基础质量门禁**：
   ```bash
   gofmt -l .        # 输出必须为空
   go vet ./...
   go test ./...
   ```
2. **内存分配与性能回归检查**：
   - 修改解析、过滤或渲染热路径时，需补充或运行基准测试并检查 `B/op` 与 `allocs/op`：
     ```bash
     go test -bench=. -benchmem ./...
     ```
   - 涉及常驻内存或 CPU 敏感改动时，需通过 `pprof`（`alloc_space` / `cpu`）或实测进程 `RSS` / 空闲 CPU% 验证无退化。

---

## 3. 已知待优化清单（当前基线评估）

> 以下项为代码库当前存在的明确瓶颈，后续迭代优先按此顺序治理：

1. `internal/ui/model.go`：`spinnerTick()` 当前无条件以 `100ms` (10 FPS) 常驻触发，空闲时仍驱动全量 `View()` 重绘。
2. `internal/agents/resolve.go` & `internal/agents/agy.go`：`readGitStatus` 与 `localAgyTitle` 在每次刷新均直接派生 `git` / `lsof` / `sqlite3` 子进程且无跨周期缓存；`localComputerName()` 在 `NewEngine` 初始化时即执行 `scutil`。
3. `internal/agents/events.go`：`ShouldRefresh` 对每条事件流 JSON 使用 `map[string]any` 反序列化，且每行均拷贝新 `[]byte`。
4. `internal/ui/view.go`：`render()` 在 `sel >= total` 时重复调用 `buildItems()`；`filterAgents()` 每帧拼接并转换全量字段小写。
5. `internal/rex/rex.go`：`RunFor` 每次调用均分配新的 `bytes.Buffer`。
