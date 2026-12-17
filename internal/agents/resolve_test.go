package agents

import (
	"os"
	"os/exec"
	"path/filepath"
	"testing"
)

func proc(name, cwd string, pid int) *procInfo {
	return &procInfo{Foreground: &procEntry{Name: name, Argv0: "-" + name, Cwd: cwd, PID: pid}}
}

func status(recs ...statusRecord) *statusInfo {
	return &statusInfo{Records: recs}
}

func TestResolveAgentsOrderingAndFields(t *testing.T) {
	data := collectOutput{
		Sessions: flexList[sessionData]{{
			SessionID:      "session:s1",
			Label:          "icy-river",
			ActiveWindowID: "window:w1",
			Windows: flexList[windowData]{{
				WindowID:       "window:w1",
				Label:          "Window abcdef12",
				FocusedBlockID: "block:b1",
				Blocks: flexList[blockData]{
					{
						BlockID: "block:b1",
						Label:   "shell",
						Process: proc("claude", "/work/api-server", 10),
						ProgramStatus: status(statusRecord{
							State: "blocked", Kind: "permission", Msg: "Allow git push?",
							UpdatedAt: "2026-01-01T09:00:00Z",
						}),
					},
					{
						BlockID: "block:b2",
						Label:   "checkout",
						Process: proc("codex", "/work/web-app", 11),
						ProgramStatus: status(statusRecord{
							State: "working", Progress: new(42.4),
							UpdatedAt: "2026-01-01T09:01:00Z",
						}),
					},
					{
						BlockID: "block:b3",
						Process: proc("omp", "/work/other", 12),
						ProgramStatus: status(statusRecord{
							State: "working", App: "omp", EffectiveApp: "omp", UpdatedAt: "2026-01-01T09:02:00Z",
						}),
					},
					{
						BlockID: "block:b4",
						Process: proc("pi", "/work/pi-app", 13),
						ProgramStatus: status(statusRecord{
							State: "done", UpdatedAt: "2026-01-01T09:03:00Z",
						}),
						TerminalTitle: &terminalTitle{Title: "π - my task - pi-app"},
					},
				},
			}},
		}},
	}

	host := Host{ID: "local", Label: "laptop", Local: true}
	got := ResolveAgents(data, host, nil)
	if len(got) != 3 {
		t.Fatalf("got %d agents, want 3 (omp must be ignored)", len(got))
	}

	// blocked > done > working
	if got[0].Agent != "claude" || got[0].State != "blocked" {
		t.Errorf("first = %s/%s, want claude/blocked", got[0].Agent, got[0].State)
	}
	if got[0].Project != "api-server" {
		t.Errorf("project = %q", got[0].Project)
	}
	if got[0].Context != "icy-river" {
		t.Errorf("context = %q, want session label when window label is default", got[0].Context)
	}
	if !got[0].IsCurrent {
		t.Error("focused block in active window should be current")
	}
	if got[0].Title != "claude" {
		t.Errorf("title = %q, want agent name when block label is shell", got[0].Title)
	}

	if got[1].Agent != "pi" || got[1].Title != "my task" {
		t.Errorf("second = %s title=%q, want pi with parsed title", got[1].Agent, got[1].Title)
	}
	if got[1].IsCurrent {
		t.Error("non-focused block must not be current")
	}

	if got[2].Agent != "codex" || got[2].Title != "checkout" {
		t.Errorf("third = %s title=%q", got[2].Agent, got[2].Title)
	}
	if got[2].Progress == nil || *got[2].Progress != 42 {
		t.Errorf("progress = %v, want 42", got[2].Progress)
	}
}

func TestResolveAgentsPrefersHigherPriorityStatusRecord(t *testing.T) {
	data := collectOutput{Sessions: flexList[sessionData]{{
		SessionID: "session:s1",
		Windows: flexList[windowData]{{
			WindowID: "window:w1",
			Blocks: flexList[blockData]{{
				BlockID: "block:b1",
				Process: proc("claude", "/work/app", 1),
				ProgramStatus: status(
					statusRecord{State: "working", UpdatedAt: "2026-01-01T09:05:00Z"},
					statusRecord{State: "error", UpdatedAt: "2026-01-01T08:00:00Z"},
				),
			}},
		}},
	}}}
	got := ResolveAgents(data, Host{ID: "local", Local: true}, nil)
	if len(got) != 1 || got[0].State != "error" {
		t.Fatalf("got %+v, want error", got)
	}
}

func TestDetectAgentFromAncestorAndStatusApp(t *testing.T) {
	data := collectOutput{Sessions: flexList[sessionData]{{
		SessionID: "session:s1",
		Windows: flexList[windowData]{{
			WindowID: "window:w1",
			Blocks: flexList[blockData]{
				{
					BlockID:       "block:b1",
					ProgramStatus: status(statusRecord{State: "idle"}),
					Process: &procInfo{
						Foreground: &procEntry{Name: "node", Cwd: "/work/app", PID: 2},
						Ancestors:  flexList[procEntry]{{Name: "claude", Cwd: "/work/root", PID: 1}},
					},
				},
				{
					BlockID: "block:b2",
					Process: proc("node", "/work/app2", 3),
					ProgramStatus: status(statusRecord{
						State: "idle", App: "amp", EffectiveApp: "amp",
					}),
				},
			},
		}},
	}}}
	got := ResolveAgents(data, Host{ID: "local", Label: "h", Local: true}, nil)
	if len(got) != 2 {
		t.Fatalf("got %d agents, want 2", len(got))
	}
	if got[0].Agent != "claude" || got[0].Project != "root" {
		t.Errorf("ancestor detection: %s project=%q", got[0].Agent, got[0].Project)
	}
	if got[1].Agent != "amp" || got[1].Project != "app2" {
		t.Errorf("status.app detection: %s project=%q", got[1].Agent, got[1].Project)
	}
}

func TestTaskTitle(t *testing.T) {
	cases := []struct {
		raw, agent, project, want string
	}{
		{"π - fix login - web-app", "pi", "web-app", "fix login"},
		{"⠋ π - fix login - web-app", "pi", "web-app", "fix login"},
		{"π ⠇ fix login - web-app", "pi", "web-app", "π ⠇ fix login"},
		{"π - [session] fix login - web-app", "pi", "web-app", "[session] fix login"},
		{"pi: refactor api", "pi", "web-app", "refactor api"},
		{"antigravity cli - build UI - app", "agy", "app", "build UI"},
		{"agy - build UI", "agy", "app", "build UI"},
		{"⠋ codex task one", "codex", "app", "codex task one"},
		{"π - web-app", "pi", "web-app", ""},     // only project left
		{"π - /abs/path", "pi", "web-app", ""},   // absolute path rejected
		{"π - ~/home/path", "pi", "web-app", ""}, // home path rejected
		{"π", "pi", "web-app", ""},               // agent name rejected
		{"", "claude", "web-app", ""},            // empty
	}
	for _, tc := range cases {
		if got := taskTitle(tc.raw, tc.agent, tc.project); got != tc.want {
			t.Errorf("taskTitle(%q, %q, %q) = %q, want %q", tc.raw, tc.agent, tc.project, got, tc.want)
		}
	}
}

func TestDefaultWindowLabelAndSanitize(t *testing.T) {
	if !isDefaultWindowLabel("Window abc123") {
		t.Error("hex window label should be default")
	}
	if isDefaultWindowLabel("Window 12345") {
		t.Error("short suffix is not a default label")
	}
	if isDefaultWindowLabel("build") {
		t.Error("named window is not default")
	}
	if got := sanitizeInline("  a\n\tb   c  "); got != "a b c" {
		t.Errorf("sanitizeInline = %q", got)
	}
	long := make([]rune, 120)
	for i := range long {
		long[i] = 'x'
	}
	if got := sanitizeInline(string(long)); len([]rune(got)) != 96 {
		t.Errorf("long sanitize len = %d, want 96", len([]rune(got)))
	}
}

func TestFlexListDecodesEmptyLuaTable(t *testing.T) {
	var out collectOutput
	if err := unmarshalFixture(t, `{"sessions":{}}`, &out); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if len(out.Sessions) != 0 {
		t.Errorf("sessions = %d, want 0", len(out.Sessions))
	}
}

func unmarshalFixture(t *testing.T, raw string, v any) error {
	t.Helper()
	return jsonUnmarshal([]byte(raw), v)
}

func TestFormatStateDetail(t *testing.T) {
	p := 50
	if got := formatStateDetail("working", &p); got != "Working 50%" {
		t.Errorf("got %q", got)
	}
	if got := formatStateDetail("blocked", nil); got != "Blocked" {
		t.Errorf("got %q", got)
	}
}

func TestResolveAgentsUsesConfiguredWhitelist(t *testing.T) {
	data := collectOutput{Sessions: flexList[sessionData]{{
		SessionID: "session:s1",
		Windows: flexList[windowData]{{
			WindowID: "window:w1",
			Blocks: flexList[blockData]{
				{
					BlockID: "block:b1",
					Process: proc("my-agent", "/work/custom", 1),
					ProgramStatus: status(statusRecord{
						State: "idle", UpdatedAt: "2026-01-01T09:00:00Z",
					}),
				},
				{
					BlockID: "block:b2",
					Process: proc("codex", "/work/codex", 2),
					ProgramStatus: status(statusRecord{
						State: "done", UpdatedAt: "2026-01-01T09:01:00Z",
					}),
				},
			},
		}},
	}}}

	whitelist := map[string]string{
		"my-agent": "myagent",
		"codex":    "custom-codex",
	}
	got := ResolveAgents(data, Host{ID: "local", Local: true}, whitelist)
	if len(got) != 2 {
		t.Fatalf("got %d agents, want 2", len(got))
	}
	if got[0].Agent != "custom-codex" {
		t.Errorf("override agent = %q, want custom-codex", got[0].Agent)
	}
	if got[1].Agent != "myagent" || got[1].Project != "custom" {
		t.Errorf("configured agent = %s project=%q, want myagent/custom", got[1].Agent, got[1].Project)
	}
}

func TestResolveAgentsUsesConfiguredAgentTaskTitle(t *testing.T) {
	data := collectOutput{Sessions: flexList[sessionData]{{
		SessionID: "session:s1",
		Windows: flexList[windowData]{{
			WindowID: "window:w1",
			Blocks: flexList[blockData]{
				{
					BlockID: "block:b1",
					Process: proc("my-agent", "/work/app", 1),
					ProgramStatus: status(statusRecord{
						State: "idle", App: "my-agent", UpdatedAt: "2026-01-01T09:00:00Z",
					}),
					TerminalTitle: &terminalTitle{Title: "myagent - custom task - app"},
				},
			},
		}},
	}}}

	got := ResolveAgents(data, Host{ID: "local", Local: true}, map[string]string{
		"my-agent": "myagent",
	})
	if len(got) != 1 {
		t.Fatalf("got %d agents, want 1", len(got))
	}
	if got[0].Title != "custom task" {
		t.Errorf("title = %q, want custom task", got[0].Title)
	}
}

func TestLoadAgentWhitelist(t *testing.T) {
	path := filepath.Join(t.TempDir(), "settings.toml")
	got, err := LoadAgentWhitelist(path)
	if err != nil {
		t.Fatalf("missing settings: %v", err)
	}
	if got["codex"] != "codex" {
		t.Errorf("missing settings should preserve default codex, got %q", got["codex"])
	}

	content := `[agents]
my-agent = "myagent"
codex = "custom-codex"
`
	if err := os.WriteFile(path, []byte(content), 0o600); err != nil {
		t.Fatal(err)
	}
	got, err = LoadAgentWhitelist(path)
	if err != nil {
		t.Fatalf("load settings: %v", err)
	}
	if got["my-agent"] != "myagent" {
		t.Errorf("configured agent = %q, want myagent", got["my-agent"])
	}
	if got["codex"] != "custom-codex" {
		t.Errorf("overridden codex = %q, want custom-codex", got["codex"])
	}
	if got["claude"] != "claude" {
		t.Errorf("built-in claude = %q, want claude", got["claude"])
	}
}

func TestLoadAgentWhitelistRejectsInvalidSettings(t *testing.T) {
	path := filepath.Join(t.TempDir(), "settings.toml")
	if err := os.WriteFile(path, []byte("[agents\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := LoadAgentWhitelist(path); err == nil {
		t.Fatal("malformed TOML should fail")
	}

	if err := os.WriteFile(path, []byte("[agents]\nempty = \"\"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := LoadAgentWhitelist(path); err == nil {
		t.Fatal("empty agent name should fail")
	}
}

func TestGitStatusDetectsUnbornBranch(t *testing.T) {
	dir := t.TempDir()
	if out, err := exec.Command("git", "-C", dir, "init").CombinedOutput(); err != nil {
		t.Fatalf("git init: %v\n%s", err, out)
	}
	if out, err := exec.Command("git", "-C", dir, "symbolic-ref", "HEAD", "refs/heads/feature").CombinedOutput(); err != nil {
		t.Fatalf("set unborn branch: %v\n%s", err, out)
	}

	if got := readGitStatus(dir).branch; got != "feature" {
		t.Fatalf("readGitStatus(unborn).branch = %q, want feature", got)
	}
}

func TestCountPorcelainLines(t *testing.T) {
	cases := map[string]int{
		"":             0,
		"\n":           0,
		"M file\n":     1,
		"M file\n?? x": 2,
	}
	for raw, want := range cases {
		if got := countPorcelainLines(raw); got != want {
			t.Errorf("countPorcelainLines(%q) = %d, want %d", raw, got, want)
		}
	}
}

func TestGitStatusCountsWorkingTreeChanges(t *testing.T) {
	dir := t.TempDir()
	if out, err := exec.Command("git", "-C", dir, "init").CombinedOutput(); err != nil {
		t.Fatalf("git init: %v\n%s", err, out)
	}
	path := filepath.Join(dir, "README.md")
	if err := os.WriteFile(path, []byte("hello\n"), 0o600); err != nil {
		t.Fatal(err)
	}

	if got := readGitStatus(dir).changes; got != 1 {
		t.Fatalf("readGitStatus(dir).changes = %d, want 1", got)
	}
}
