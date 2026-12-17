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

// ShouldRefresh reports whether a rex events JSON line should trigger a data refresh.
func ShouldRefresh(line []byte) bool {
	if len(line) == 0 {
		return false
	}
	var obj map[string]any
	if err := json.Unmarshal(line, &obj); err != nil {
		return false
	}
	rawType, _ := obj["type"].(string)
	if rawType == "" {
		rawType, _ = obj["event"].(string)
	}
	eventType := strings.ToLower(rawType)
	if eventType == "" || strings.HasPrefix(eventType, "client_") {
		return false
	}
	if eventType == "session_event" {
		payload, _ := obj["payload"].(map[string]any)
		inner, _ := payload["event"].(map[string]any)
		innerType, _ := inner["type"].(string)
		innerLower := strings.ToLower(innerType)
		if innerLower == "" || strings.HasPrefix(innerLower, "client_") {
			return false
		}
		if innerLower == "block_event" {
			ep, _ := inner["payload"].(map[string]any)
			name, _ := ep["name"].(string)
			if ignoredBlockEvents[strings.ToLower(name)] {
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

			lines := make(chan []byte, 64)
			go func() {
				defer close(lines)
				scanner := bufio.NewScanner(stdout)
				scanner.Buffer(make([]byte, 64*1024), 4*1024*1024)
				for scanner.Scan() {
					line := append([]byte(nil), scanner.Bytes()...)
					select {
					case lines <- line:
					case <-ctx.Done():
						return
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
				case line, ok := <-lines:
					if !ok {
						break loop
					}
					if !ShouldRefresh(line) {
						continue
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
