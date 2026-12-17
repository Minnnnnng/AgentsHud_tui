// Package rex wraps the rex CLI binary.
package rex

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"
)

// CLI runs the rex command line binary.
type CLI struct {
	Bin string
}

// Locate finds the rex binary: REX_BIN, PATH, then the usual install locations.
func Locate() string {
	if explicit := os.Getenv("REX_BIN"); explicit != "" && isExecutable(explicit) {
		return explicit
	}
	for _, dir := range filepath.SplitList(os.Getenv("PATH")) {
		if dir == "" {
			continue
		}
		candidate := filepath.Join(dir, "rex")
		if isExecutable(candidate) {
			return candidate
		}
	}
	home, _ := os.UserHomeDir()
	fallbacks := []string{
		"/opt/homebrew/bin/rex",
		"/usr/local/bin/rex",
		filepath.Join(home, ".local", "bin", "rex"),
		filepath.Join(home, "Library", "Application Support", "com.superlogical.rex", "RexServer", "Versions", "Current", "Rex Server.app", "Contents", "MacOS", "rex"),
	}
	for _, candidate := range fallbacks {
		if isExecutable(candidate) {
			return candidate
		}
	}
	return ""
}

func isExecutable(path string) bool {
	info, err := os.Stat(path)
	return err == nil && !info.IsDir() && info.Mode()&0o111 != 0
}

func timeoutFlag(d time.Duration) string {
	if d < time.Second {
		ms := d.Milliseconds()
		if ms < 1 {
			ms = 1
		}
		return fmt.Sprintf("%dms", ms)
	}
	secs := int(d / time.Second)
	return fmt.Sprintf("%ds", secs)
}

// RunFor runs rex with optional remote server and timeout. A zero timeout passes
// no --timeout flag and relies on ctx alone (used for the long-lived events stream).
// Commands against a remote host get the same --timeout/-S prefix the macOS HUD uses.
func (c CLI) RunFor(ctx context.Context, server string, timeout time.Duration, args ...string) ([]byte, string, error) {
	if timeout > 0 {
		var cancel context.CancelFunc
		ctx, cancel = context.WithTimeout(ctx, timeout+3*time.Second)
		defer cancel()
	}
	full := make([]string, 0, len(args)+4)
	if server != "" {
		t := timeout
		if t <= 0 {
			t = 4 * time.Second
		}
		full = append(full, "--timeout", timeoutFlag(t), "-S", server)
	}
	full = append(full, args...)

	cmd := exec.CommandContext(ctx, c.Bin, full...)
	cmd.WaitDelay = 500 * time.Millisecond
	var stdout, stderr bytes.Buffer
	cmd.Stdout = &stdout
	cmd.Stderr = &stderr
	err := cmd.Run()
	errText := strings.TrimSpace(stderr.String())
	if err != nil {
		if errors.Is(ctx.Err(), context.DeadlineExceeded) {
			return nil, errText, fmt.Errorf("timed out")
		}
		if errText != "" {
			return stdout.Bytes(), errText, fmt.Errorf("%s", errText)
		}
		return stdout.Bytes(), errText, err
	}
	return stdout.Bytes(), errText, nil
}
