package agents

import (
	"bufio"
	"context"
	"encoding/json"
	"os/exec"
	"strings"
	"time"

	"github.com/minnnnnng/rex-agents-tui/internal/rex"
)

var ignoredBlockEvents = map[string]bool{
	"size_changed":      true,
	"selection_copied":  true,
	"clipboard_written": true,
	"ports_changed":     true,
	"url_clicked":       true,
	"bell":              true,
	"title_changed":     true,
	"modes_changed":     true,
}

type eventEnvelope struct {
	Type    string              `json:"type"`
	Event   string              `json:"event"`
	Payload sessionEventPayload `json:"payload"`
}

type sessionEventPayload struct {
	Event innerEvent `json:"event"`
}

type innerEvent struct {
	Type    string            `json:"type"`
	Payload blockEventPayload `json:"payload"`
}

type blockEventPayload struct {
	Name string `json:"name"`
}

// ShouldRefresh reports whether a rex events JSON line should trigger a data refresh.
func ShouldRefresh(line []byte) bool {
	if len(line) == 0 {
		return false
	}
	var obj eventEnvelope
	if err := json.Unmarshal(line, &obj); err != nil {
		return false
	}
	rawType := obj.Type
	if rawType == "" {
		rawType = obj.Event
	}
	eventType := strings.ToLower(rawType)
	if eventType == "" || strings.HasPrefix(eventType, "client_") {
		return false
	}
	if eventType == "session_event" {
		innerLower := strings.ToLower(obj.Payload.Event.Type)
		if innerLower == "" || strings.HasPrefix(innerLower, "client_") {
			return false
		}
		if innerLower == "block_event" {
			if ignoredBlockEvents[strings.ToLower(obj.Payload.Event.Payload.Name)] {
				return false
			}
		}
	}
	return true
}

// WatchEvents streams rex events and emits a signal (at most one per debounce
// window) when something worth re-collecting happens. It reconnects on exit.
func WatchEvents(ctx context.Context, cli rex.CLI) <-chan struct{} {
	out := make(chan struct{}, 1)
	go func() {
		for ctx.Err() == nil {
			cmd := exec.CommandContext(ctx, cli.Bin, "events", "--all", "--json")
			cmd.WaitDelay = 500 * time.Millisecond
			stdout, err := cmd.StdoutPipe()
			if err != nil {
				sleepCtx(ctx, 2*time.Second)
				continue
			}
			if err := cmd.Start(); err != nil {
				sleepCtx(ctx, 2*time.Second)
				continue
			}
			// The stream (re)connected: data may be stale.
			signal(out)

			refreshEvents := make(chan struct{}, 1)
			go func() {
				defer close(refreshEvents)
				scanner := bufio.NewScanner(stdout)
				scanner.Buffer(make([]byte, 16*1024), 4*1024*1024)
				for scanner.Scan() {
					if ShouldRefresh(scanner.Bytes()) {
						signal(refreshEvents)
					}
				}
			}()

			var timer *time.Timer
			var timerC <-chan time.Time
			pending := false
		loop:
			for {
				select {
				case <-ctx.Done():
					_ = cmd.Process.Kill()
					break loop
				case _, ok := <-refreshEvents:
					if !ok {
						break loop
					}
					pending = true
					if timer == nil {
						timer = time.NewTimer(150 * time.Millisecond)
					} else {
						if !timer.Stop() {
							select {
							case <-timer.C:
							default:
							}
						}
						timer.Reset(150 * time.Millisecond)
					}
					timerC = timer.C
				case <-timerC:
					timerC = nil
					if pending {
						pending = false
						signal(out)
					}
				}
			}
			if timer != nil {
				timer.Stop()
			}
			_ = cmd.Process.Kill()
			_ = cmd.Wait()
			if ctx.Err() != nil {
				return
			}
			sleepCtx(ctx, 2*time.Second)
		}
		close(out)
	}()
	return out
}

func signal(ch chan struct{}) {
	select {
	case ch <- struct{}{}:
	default:
	}
}

func sleepCtx(ctx context.Context, d time.Duration) {
	t := time.NewTimer(d)
	defer t.Stop()
	select {
	case <-ctx.Done():
	case <-t.C:
	}
}
