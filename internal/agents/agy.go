package agents

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"time"
)

type agyPaths struct {
	database string
	presence string
	lsof     string
	sqlite   string
}

var (
	agyPathsOnce sync.Once
	cachedAgy    agyPaths
)

func getAgyPaths() agyPaths {
	agyPathsOnce.Do(func() {
		home, err := os.UserHomeDir()
		if err != nil || home == "" {
			return
		}
		root := filepath.Join(home, ".gemini", "antigravity-cli")
		presence, err := filepath.EvalSymlinks(filepath.Join(root, "presence"))
		if err != nil {
			return
		}
		lsof, err := exec.LookPath("lsof")
		if err != nil {
			lsof = "/usr/sbin/lsof"
		}
		sqlite, err := exec.LookPath("sqlite3")
		if err != nil {
			return
		}
		cachedAgy = agyPaths{
			database: filepath.Join(root, "conversation_summaries.db"),
			presence: presence,
			lsof:     lsof,
			sqlite:   sqlite,
		}
	})
	return cachedAgy
}

type agyTitleEntry struct {
	dbMtime time.Time
	title   string
}

var (
	agyCacheMu    sync.Mutex
	agyPIDToID    = map[int]string{}
	agyTitleCache = map[string]agyTitleEntry{}
)

// localAgyTitle reads the conversation title for a local Antigravity CLI
// process from its read-only summaries DB, keyed by the presence lock the
// process holds. Returns "" when unavailable.
func localAgyTitle(pid int) string {
	if pid <= 0 {
		return ""
	}
	paths := getAgyPaths()
	if paths.database == "" || paths.sqlite == "" {
		return ""
	}
	dbInfo, err := os.Stat(paths.database)
	if err != nil {
		return ""
	}
	dbMtime := dbInfo.ModTime()

	agyCacheMu.Lock()
	id, hasID := agyPIDToID[pid]
	agyCacheMu.Unlock()

	if !hasID {
		id = lookupAgyConversationID(paths, pid)
		if id == "" {
			return ""
		}
		agyCacheMu.Lock()
		if len(agyPIDToID) > 256 {
			clear(agyPIDToID)
		}
		agyPIDToID[pid] = id
		agyCacheMu.Unlock()
	}

	agyCacheMu.Lock()
	cached, ok := agyTitleCache[id]
	agyCacheMu.Unlock()
	if ok && cached.dbMtime.Equal(dbMtime) {
		return cached.title
	}

	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, paths.sqlite, "-readonly", paths.database,
		"SELECT title FROM conversation_summaries WHERE conversation_id = '"+id+"'")
	cmd.WaitDelay = 500 * time.Millisecond
	out, err := cmd.Output()
	if err != nil {
		return ""
	}
	title := strings.TrimSpace(string(out))

	agyCacheMu.Lock()
	if len(agyTitleCache) > 256 {
		clear(agyTitleCache)
	}
	agyTitleCache[id] = agyTitleEntry{dbMtime: dbMtime, title: title}
	agyCacheMu.Unlock()
	return title
}

func lookupAgyConversationID(paths agyPaths, pid int) string {
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, paths.lsof, "-nP", "-p", strconv.Itoa(pid), "-Fn")
	cmd.WaitDelay = 500 * time.Millisecond
	files, err := cmd.Output()
	if err != nil {
		return ""
	}
	prefix := "n" + paths.presence + "/"
	var found string
	for _, line := range strings.Split(string(files), "\n") {
		if !strings.HasPrefix(line, prefix) || !strings.HasSuffix(line, ".lock") {
			continue
		}
		name := line[len(prefix) : len(line)-len(".lock")]
		if !isUUID(name) {
			continue
		}
		lower := strings.ToLower(name)
		if found != "" && found != lower {
			return ""
		}
		found = lower
	}
	return found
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
