package agents

import (
	"context"
	"encoding/json"
	"os/exec"
	"runtime"
	"strings"
	"time"
)

type clientList struct {
	Clients flexList[clientRecord] `json:"clients"`
}

type clientRecord struct {
	ID              string           `json:"client_id"`
	Info            *clientInfo      `json:"info"`
	Principal       *clientPrincipal `json:"principal"`
	ConnectionState string           `json:"connection_state"`
}

type clientInfo struct {
	Kind     string `json:"kind"`
	Platform string `json:"platform"`
	Name     string `json:"name"`
	Label    string `json:"label"`
}

type clientPrincipal struct {
	Transport string `json:"transport"`
}

// Jump focuses the agent's pane and switches Rex to its session/window.
// A non-empty notice is shown to the user; warning marks it as a problem.
func (e *Engine) Jump(ctx context.Context, a Agent) (notice string, warning bool) {
	payload, _ := json.Marshal(map[string]string{
		"session_id": a.SessionID,
		"block_id":   a.BlockID,
	})
	if a.Local {
		return e.jumpLocal(ctx, a, string(payload))
	}
	return e.jumpRemote(ctx, a, string(payload))
}

func (e *Engine) jumpLocal(ctx context.Context, a Agent, payload string) (string, bool) {
	if _, _, err := e.CLI.RunFor(ctx, "", 4*time.Second, "api", "call", "session.focus_block", payload); err != nil {
		return "Could not focus pane: " + clip(err.Error(), 80), true
	}
	e.openRex(ctx)
	if clientID := e.resolveMacAppClient(ctx, "", 4*time.Second, false); clientID != "" {
		_, stderr, err := e.CLI.RunFor(ctx, "", 4*time.Second,
			"-C", clientID, "do", "session.select",
			"session_id="+a.SessionID, "window_id="+a.WindowID)
		if err != nil {
			if isRemoteControlDisabled(stderr) {
				return "Enable Remote Control in Rex Settings → General", true
			}
			msg := strings.TrimSpace(stderr)
			if msg == "" {
				msg = err.Error()
			}
			return "Could not switch Rex tab: " + clip(msg, 80), true
		}
	}
	return "", false
}

func (e *Engine) jumpRemote(ctx context.Context, a Agent, payload string) (string, bool) {
	if _, stderr, err := e.CLI.RunFor(ctx, a.HostID, 8*time.Second, "api", "call", "session.focus_block", payload); err != nil {
		lower := strings.ToLower(stderr + " " + err.Error())
		switch {
		case strings.Contains(lower, "not_found") || strings.Contains(lower, "not found"):
			return "Pane closed on " + a.HostLabel, true
		case strings.Contains(lower, "timeout") || strings.Contains(lower, "deadline") || strings.Contains(lower, "timed out"):
			return "Timed out reaching " + a.HostLabel, true
		default:
			msg := strings.TrimSpace(stderr)
			if msg == "" {
				msg = err.Error()
			}
			return "Could not reach " + a.HostLabel + ": " + clip(msg, 80), true
		}
	}
	e.openRex(ctx)
	if clientID := e.resolveMacAppClient(ctx, a.HostID, 8*time.Second, true); clientID != "" {
		_, stderr, err := e.CLI.RunFor(ctx, a.HostID, 8*time.Second,
			"-C", clientID, "do", "session.select",
			"session_id="+a.SessionID, "window_id="+a.WindowID)
		if err != nil && isRemoteControlDisabled(stderr) {
			return "Enable Remote Control in Rex Settings → General", true
		}
	}
	return "", false
}

func (e *Engine) openRex(ctx context.Context) {
	if runtime.GOOS != "darwin" {
		return
	}
	c, cancel := context.WithTimeout(ctx, 2*time.Second)
	defer cancel()
	_ = exec.CommandContext(c, "open", "-a", "Rex").Run()
}

// resolveMacAppClient picks the Rex.app client to send session.select to,
// mirroring the macOS HUD's preference order.
func (e *Engine) resolveMacAppClient(ctx context.Context, server string, timeout time.Duration, remote bool) string {
	out, _, err := e.CLI.RunFor(ctx, server, timeout, "client", "ls", "--json")
	if err != nil {
		return ""
	}
	var list clientList
	if err := json.Unmarshal(out, &list); err != nil {
		return ""
	}
	var macApps []clientRecord
	for _, c := range list.Clients {
		if c.Info != nil && c.Info.Kind == "app" && c.Info.Platform == "macos" {
			macApps = append(macApps, c)
		}
	}
	localName := e.localComputerName()
	candidates := macApps
	if remote {
		candidates = nil
		for _, c := range macApps {
			if localName != "" && c.Info.Label == localName {
				candidates = append(candidates, c)
				continue
			}
			if c.Principal != nil && c.Principal.Transport != "" && c.Principal.Transport != "unix" {
				candidates = append(candidates, c)
			}
		}
	}
	if localName != "" {
		for _, c := range candidates {
			if c.ConnectionState == "connected" && c.Info.Name == "Rex" && c.Info.Label == localName {
				return c.ID
			}
		}
	}
	for _, c := range candidates {
		if c.ConnectionState == "connected" && c.Info.Name == "Rex" {
			return c.ID
		}
	}
	for _, c := range candidates {
		if c.ConnectionState == "connected" {
			return c.ID
		}
	}
	if len(candidates) > 0 {
		return candidates[0].ID
	}
	return ""
}

func isRemoteControlDisabled(stderr string) bool {
	lower := strings.ToLower(stderr)
	return strings.Contains(lower, "remote control") || strings.Contains(lower, "not accepting actions")
}

func clip(text string, max int) string {
	runes := []rune(strings.TrimSpace(text))
	if len(runes) <= max {
		return string(runes)
	}
	if max <= 1 {
		return string(runes[:max])
	}
	return string(runes[:max-1]) + "…"
}
