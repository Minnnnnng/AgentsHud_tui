package agents

import (
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
)

// localAgyTitle reads the conversation title for a local Antigravity CLI
// process from its read-only summaries DB, keyed by the presence lock the
// process holds. Returns "" when unavailable.
func localAgyTitle(pid int) string {
	if pid <= 0 {
		return ""
	}
	home, err := os.UserHomeDir()
	if err != nil || home == "" {
		return ""
	}
	root := filepath.Join(home, ".gemini", "antigravity-cli")
	database := filepath.Join(root, "conversation_summaries.db")
	if _, err := os.Stat(database); err != nil {
		return ""
	}
	presence, err := filepath.EvalSymlinks(filepath.Join(root, "presence"))
	if err != nil {
		return ""
	}
	lsof, err := exec.LookPath("lsof")
	if err != nil {
		lsof = "/usr/sbin/lsof"
	}
	files, err := exec.Command(lsof, "-nP", "-p", strconv.Itoa(pid), "-Fn").Output()
	if err != nil {
		return ""
	}
	prefix := "n" + presence + "/"
	ids := map[string]bool{}
	for _, line := range strings.Split(string(files), "\n") {
		if !strings.HasPrefix(line, prefix) || !strings.HasSuffix(line, ".lock") {
			continue
		}
		name := strings.TrimSuffix(strings.TrimPrefix(line, prefix), ".lock")
		if isUUID(name) {
			ids[strings.ToLower(name)] = true
		}
	}
	if len(ids) != 1 {
		return ""
	}
	sqlite, err := exec.LookPath("sqlite3")
	if err != nil {
		return ""
	}
	for id := range ids {
		out, err := exec.Command(sqlite, "-readonly", database,
			"SELECT title FROM conversation_summaries WHERE conversation_id = '"+id+"'").Output()
		if err != nil {
			return ""
		}
		return strings.TrimSpace(string(out))
	}
	return ""
}

func isUUID(s string) bool {
	if len(s) != 36 {
		return false
	}
	for i, ch := range s {
		switch i {
		case 8, 13, 18, 23:
			if ch != '-' {
				return false
			}
		default:
			if !((ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f') || (ch >= 'A' && ch <= 'F')) {
				return false
			}
		}
	}
	return true
}
