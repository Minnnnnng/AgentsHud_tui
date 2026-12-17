package agents

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"sort"
	"strings"
	"sync"
	"time"
	"unicode/utf8"
)

// flexList decodes JSON arrays, plus the "{}" that Rex's Lua serializer emits for
// an empty table.
type flexList[T any] []T

func (l *flexList[T]) UnmarshalJSON(b []byte) error {
	t := bytes.TrimSpace(b)
	if len(t) == 0 || string(t) == "null" || string(t) == "{}" {
		*l = nil
		return nil
	}
	var v []T
	if err := json.Unmarshal(t, &v); err != nil {
		return err
	}
	*l = v
	return nil
}

type collectOutput struct {
	Sessions flexList[sessionData] `json:"sessions"`
}

type sessionData struct {
	SessionID      string               `json:"session_id"`
	Label          string               `json:"label"`
	ActiveWindowID string               `json:"active_window_id"`
	Windows        flexList[windowData] `json:"windows"`
}

type windowData struct {
	WindowID       string              `json:"window_id"`
	Label          string              `json:"label"`
	FocusedBlockID string              `json:"focused_block_id"`
	Blocks         flexList[blockData] `json:"blocks"`
}

type blockData struct {
	BlockID       string         `json:"block_id"`
	Label         string         `json:"label"`
	Process       *procInfo      `json:"process"`
	ProgramStatus *statusInfo    `json:"program_status"`
	TerminalTitle *terminalTitle `json:"terminal_title"`
}

type procInfo struct {
	Foreground *procEntry          `json:"foreground"`
	Ancestors  flexList[procEntry] `json:"ancestors"`
}

type procEntry struct {
	PID         int    `json:"pid"`
	Argv0       string `json:"argv0"`
	Name        string `json:"name"`
	Script      string `json:"script"`
	InvokedPath string `json:"invoked_path"`
	Path        string `json:"path"`
	Cwd         string `json:"cwd"`
}

type statusInfo struct {
	Records flexList[statusRecord] `json:"records"`
}

type statusRecord struct {
	State        string   `json:"state"`
	Kind         string   `json:"kind"`
	Progress     *float64 `json:"progress"`
	App          string   `json:"app"`
	EffectiveApp string   `json:"effective_app"`
	Title        string   `json:"title"`
	Msg          string   `json:"msg"`
	UpdatedAt    string   `json:"updated_at"`
}

type terminalTitle struct {
	Title string `json:"title"`
}

type resolvedStatus struct {
	state     string
	kind      string
	progress  *int
	app       string
	title     string
	msg       string
	updatedAt string
}

func defaultAgentWhitelist() map[string]string {
	return map[string]string{
		"pi":              "pi",
		"agy":             "agy",
		"antigravity":     "agy",
		"antigravity-cli": "agy",
		"claude":          "claude",
		"codex":           "codex",
		"opencode":        "opencode",
		"amp":             "amp",
		"aider":           "aider",
		"gemini":          "gemini",
		"crush":           "crush",
	}
}

func lookupAgent(raw string, whitelist map[string]string) (string, bool) {
	if whitelist == nil {
		whitelist = defaultAgentWhitelist()
	}
	matched, ok := whitelist[normalizeProcToken(raw)]
	return matched, ok
}

var statePriority = map[string]int{
	"blocked": 1,
	"error":   2,
	"done":    3,
	"working": 4,
	"idle":    5,
	"unknown": 6,
}

// ResolveAgents turns raw block data into sorted Agent entries.
func ResolveAgents(data collectOutput, host Host, whitelist map[string]string) []Agent {
	var entries []Agent
	branchStatusCache := map[string]gitRepoStatus{}
	for sIdx, sess := range data.Sessions {
		sessionLabel := firstNonEmpty(sess.Label, sess.SessionID)
		for wIdx, win := range sess.Windows {
			windowContext := ""
			if win.Label != "" && !isDefaultWindowLabel(win.Label) {
				windowContext = win.Label
			} else if sessionLabel != host.Label {
				windowContext = sessionLabel
			}
			activeWindow := sess.ActiveWindowID == "" || win.WindowID == sess.ActiveWindowID
			for bIdx, blk := range win.Blocks {
				status := pickBestStatus(blk.ProgramStatus)
				agentName, cwd, pid := detectAgentFromProcess(blk.Process, whitelist)
				if agentName == "" && status.app != "" {
					if matched, ok := lookupAgent(status.app, whitelist); ok {
						agentName = matched
						if blk.Process != nil && blk.Process.Foreground != nil {
							cwd = blk.Process.Foreground.Cwd
						}
					}
				}
				if agentName == "" {
					continue
				}
				project := basename(cwd)
				if project == "" {
					project = sessionLabel
				}
				branchStatus, ok := branchStatusCache[cwd]
				if !ok {
					branchStatus = readGitStatus(cwd)
					branchStatusCache[cwd] = branchStatus
				}
				title := resolveTitle(agentName, blk, status, project, host.Local, pid, whitelist)
				isCurrent := host.Local && activeWindow && win.FocusedBlockID == blk.BlockID
				entries = append(entries, Agent{
					ID:            host.ID + "|" + sess.SessionID + "|" + blk.BlockID,
					HostID:        host.ID,
					HostLabel:     host.Label,
					Local:         host.Local,
					SessionID:     sess.SessionID,
					SessionLabel:  sessionLabel,
					WindowID:      win.WindowID,
					WindowLabel:   win.Label,
					BlockID:       blk.BlockID,
					BlockLabel:    blk.Label,
					Project:       project,
					Context:       windowContext,
					Branch:        branchStatus.branch,
					BranchChanges: branchStatus.changes,
					Agent:         agentName,
					Title:         title,
					State:         status.state,
					Kind:          status.kind,
					Progress:      status.progress,
					Msg:           status.msg,
					UpdatedAt:     status.updatedAt,
					IsCurrent:     isCurrent,
					prio:          priorityOf(status.state),
					sIdx:          sIdx,
					wIdx:          wIdx,
					bIdx:          bIdx,
				})
			}
		}
	}

	sort.SliceStable(entries, func(i, j int) bool {
		a, b := entries[i], entries[j]
		if a.prio != b.prio {
			return a.prio < b.prio
		}
		if a.UpdatedAt != b.UpdatedAt {
			return a.UpdatedAt > b.UpdatedAt
		}
		if a.Local != b.Local {
			return a.Local
		}
		if a.sIdx != b.sIdx {
			return a.sIdx < b.sIdx
		}
		if a.wIdx != b.wIdx {
			return a.wIdx < b.wIdx
		}
		return a.bIdx < b.bIdx
	})
	return entries
}

func resolveTitle(agentName string, blk blockData, status resolvedStatus, project string, local bool, pid int, whitelist map[string]string) string {
	if blk.Label != "" && blk.Label != "shell" {
		return blk.Label
	}
	if agentName == "agy" && local && pid > 0 {
		if title := sanitizeInline(localAgyTitle(pid)); title != "" {
			return title
		}
	}
	termTitle := ""
	if blk.TerminalTitle != nil {
		termTitle = blk.TerminalTitle.Title
	}
	if title := taskTitle(termTitle, agentName, project); title != "" {
		return title
	}
	if matched, ok := lookupAgent(status.app, whitelist); ok && matched == agentName {
		if title := taskTitle(status.title, agentName, project); title != "" {
			return title
		}
	}
	return agentName
}

func priorityOf(state string) int {
	if p, ok := statePriority[state]; ok {
		return p
	}
	return statePriority["unknown"]
}

func firstNonEmpty(values ...string) string {
	for _, v := range values {
		if v != "" {
			return v
		}
	}
	return ""
}

func pickBestStatus(info *statusInfo) resolvedStatus {
	if info == nil || len(info.Records) == 0 {
		return resolvedStatus{state: "unknown"}
	}
	var best statusRecord
	bestPrio := 1 << 30
	bestTime := ""
	for _, rec := range info.Records {
		state := rec.State
		if state == "" {
			state = "idle"
		}
		state = strings.ToLower(state)
		prio, ok := statePriority[state]
		if !ok {
			prio = statePriority["idle"]
		}
		if prio < bestPrio || (prio == bestPrio && rec.UpdatedAt > bestTime) {
			best = rec
			bestPrio = prio
			bestTime = rec.UpdatedAt
		}
	}
	state := best.State
	if state == "" {
		state = "idle"
	}
	state = strings.ToLower(state)
	out := resolvedStatus{
		state:     state,
		kind:      best.Kind,
		app:       firstNonEmpty(best.EffectiveApp, best.App),
		title:     best.Title,
		msg:       best.Msg,
		updatedAt: best.UpdatedAt,
	}
	if best.Progress != nil {
		p := int(*best.Progress + 0.5)
		if *best.Progress < 0 {
			p = int(*best.Progress - 0.5)
		}
		out.progress = &p
	}
	return out
}

func normalizeProcToken(raw string) string {
	base := basename(raw)
	for strings.HasPrefix(base, "-") {
		base = strings.TrimPrefix(base, "-")
	}
	if base == "" {
		return ""
	}
	return strings.ToLower(base)
}

func matchProcess(entry *procEntry, whitelist map[string]string) string {
	if entry == nil {
		return ""
	}
	for _, raw := range []string{entry.Argv0, entry.Name, entry.Script, entry.InvokedPath, entry.Path} {
		if raw == "" {
			continue
		}
		if matched, ok := lookupAgent(raw, whitelist); ok {
			return matched
		}
	}
	return ""
}

func detectAgentFromProcess(info *procInfo, whitelist map[string]string) (agentName string, cwd string, pid int) {
	if info == nil {
		return "", "", 0
	}
	if matched := matchProcess(info.Foreground, whitelist); matched != "" {
		return matched, info.Foreground.Cwd, info.Foreground.PID
	}
	for i := range info.Ancestors {
		anc := &info.Ancestors[i]
		if matched := matchProcess(anc, whitelist); matched != "" {
			cwd = anc.Cwd
			if cwd == "" && info.Foreground != nil {
				cwd = info.Foreground.Cwd
			}
			return matched, cwd, anc.PID
		}
	}
	return "", "", 0
}

func basename(path string) string {
	if path == "" {
		return ""
	}
	trimmed := path
	for len(trimmed) > 1 && strings.HasSuffix(trimmed, "/") {
		trimmed = strings.TrimSuffix(trimmed, "/")
	}
	if trimmed == "/" {
		return "/"
	}
	if i := strings.LastIndex(trimmed, "/"); i >= 0 {
		return trimmed[i+1:]
	}
	return trimmed
}

func isDefaultWindowLabel(label string) bool {
	if !strings.HasPrefix(label, "Window ") {
		return false
	}
	suffix := label[len("Window "):]
	if len(suffix) < 6 {
		return false
	}
	for _, ch := range suffix {
		if !((ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f') || (ch >= 'A' && ch <= 'F')) {
			return false
		}
	}
	return true
}

func sanitizeInline(text string) string {
	if text == "" {
		return ""
	}
	collapsed := strings.Join(strings.Fields(text), " ")
	if collapsed == "" {
		return ""
	}
	runes := []rune(collapsed)
	if len(runes) > 96 {
		return string(runes[:93]) + "..."
	}
	return collapsed
}

func trimLeadingSpinner(text string) string {
	r, size := utf8.DecodeRuneInString(text)
	if size == 0 {
		return text
	}
	switch r {
	case '⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏':
		rest := text[size:]
		trimmed := strings.TrimLeft(rest, " \t\n\r")
		if len(trimmed) < len(rest) {
			return trimmed
		}
	}
	return text
}

func taskTitle(raw, agentName, project string) string {
	text := strings.TrimSpace(raw)
	if text == "" {
		return ""
	}
	text = trimLeadingSpinner(text)
	if agentName == "codex" {
		return sanitizeInline(text)
	}

	var names []string
	switch agentName {
	case "pi":
		names = []string{"π", "pi"}
	case "agy":
		names = []string{"antigravity cli", "antigravity", "agy"}
	default:
		names = []string{agentName}
	}
	lower := strings.ToLower(text)
prefixes:
	for _, name := range names {
		for _, sep := range []string{" - ", ": "} {
			if strings.HasPrefix(lower, strings.ToLower(name)+sep) {
				text = text[len(name)+len(sep):]
				break prefixes
			}
		}
	}
	if project != "" {
		suffix := " - " + project
		if strings.HasSuffix(text, suffix) {
			text = strings.TrimSuffix(text, suffix)
		}
	}
	title := sanitizeInline(text)
	if title == "" || title == project || strings.HasPrefix(title, "/") || strings.HasPrefix(title, "~/") {
		return ""
	}
	lowerTitle := strings.ToLower(title)
	for _, name := range names {
		if lowerTitle == name {
			return ""
		}
	}
	return title
}

func formatStateDetail(state string, progress *int) string {
	switch state {
	case "blocked":
		return "Blocked"
	case "working":
		if progress != nil {
			return fmt.Sprintf("Working %d%%", *progress)
		}
		return "Working"
	case "error":
		return "Error"
	case "done":
		return "Done"
	case "idle":
		return "Idle"
	default:
		return "Unknown"
	}
}

type gitRepoStatus struct {
	branch  string
	changes int
}

type gitStatusCacheEntry struct {
	status    gitRepoStatus
	checkedAt time.Time
	headMtime time.Time
	headPath  string
}

const gitStatusTTL = 3 * time.Second

var (
	gitStatusMu    sync.Mutex
	gitStatusCache = map[string]gitStatusCacheEntry{}
)

func readGitStatus(cwd string) gitRepoStatus {
	if cwd == "" {
		return gitRepoStatus{}
	}
	now := time.Now()
	gitStatusMu.Lock()
	cached, hasCached := gitStatusCache[cwd]
	gitStatusMu.Unlock()

	if hasCached && now.Sub(cached.checkedAt) < gitStatusTTL {
		if cached.headPath == "" {
			return cached.status
		}
		if info, err := os.Stat(cached.headPath); err == nil && info.ModTime().Equal(cached.headMtime) {
			return cached.status
		}
	}

	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
	defer cancel()

	branch := ""
	headMtime := time.Time{}
	headPath := cached.headPath
	if hasCached && headPath != "" {
		if info, err := os.Stat(headPath); err == nil && info.ModTime().Equal(cached.headMtime) {
			branch = cached.status.branch
			headMtime = cached.headMtime
		}
	}

	if branch == "" {
		cmd := exec.CommandContext(ctx, "git", "-C", cwd, "symbolic-ref", "--short", "HEAD")
		cmd.WaitDelay = 500 * time.Millisecond
		branchOut, err := cmd.Output()
		if err != nil {
			gitStatusMu.Lock()
			if len(gitStatusCache) > 128 {
				clear(gitStatusCache)
			}
			gitStatusCache[cwd] = gitStatusCacheEntry{checkedAt: now}
			gitStatusMu.Unlock()
			return gitRepoStatus{}
		}
		branch = strings.TrimSpace(string(branchOut))
		if headPath == "" {
			headPath = findGitHead(cwd)
		}
		if headPath != "" {
			if info, err := os.Stat(headPath); err == nil {
				headMtime = info.ModTime()
			}
		}
	}

	statusCmd := exec.CommandContext(ctx, "git", "-C", cwd, "status", "--porcelain")
	statusCmd.WaitDelay = 500 * time.Millisecond
	statusOut, err := statusCmd.Output()
	changes := 0
	if err == nil {
		changes = countPorcelainLines(string(statusOut))
	}
	res := gitRepoStatus{branch: branch, changes: changes}

	gitStatusMu.Lock()
	if len(gitStatusCache) > 128 {
		clear(gitStatusCache)
	}
	gitStatusCache[cwd] = gitStatusCacheEntry{
		status:    res,
		checkedAt: now,
		headMtime: headMtime,
		headPath:  headPath,
	}
	gitStatusMu.Unlock()
	return res
}

func findGitHead(cwd string) string {
	dir := cwd
	for {
		candidate := filepath.Join(dir, ".git", "HEAD")
		if _, err := os.Stat(candidate); err == nil {
			return candidate
		}
		parent := filepath.Dir(dir)
		if parent == dir {
			return ""
		}
		dir = parent
	}
}

func countPorcelainLines(raw string) int {
	text := strings.TrimRight(raw, "\n")
	if text == "" {
		return 0
	}
	return len(strings.Split(text, "\n"))
}
