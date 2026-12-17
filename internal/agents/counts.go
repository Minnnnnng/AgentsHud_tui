package agents

import (
	"fmt"
	"strings"
)

// Counts summarizes agent states the way the menu bar HUD does: blocked and
// error share the attention counter.
type Counts struct {
	Blocked int
	Done    int
	Working int
	Total   int
}

func Count(list []Agent) Counts {
	var c Counts
	c.Total = len(list)
	for _, a := range list {
		switch a.State {
		case "blocked", "error":
			c.Blocked++
		case "done":
			c.Done++
		case "working":
			c.Working++
		}
	}
	return c
}

// FormatStatusline renders a plain one-line summary for tmux/Rex status bars.
func FormatStatusline(list []Agent) string {
	c := Count(list)
	if c.Total == 0 {
		return "no agents"
	}
	var parts []string
	if c.Blocked > 0 {
		parts = append(parts, fmt.Sprintf("● %d", c.Blocked))
	}
	if c.Done > 0 {
		parts = append(parts, fmt.Sprintf("✓ %d", c.Done))
	}
	if c.Working > 0 {
		parts = append(parts, fmt.Sprintf("⠋ %d", c.Working))
	}
	if len(parts) == 0 {
		return fmt.Sprintf("%d idle", c.Total)
	}
	return strings.Join(parts, "  ")
}
