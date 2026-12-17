package agents

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestDefaultSettingsPath(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("XDG_CONFIG_HOME", dir)

	got, err := defaultSettingsPath()
	if err != nil {
		t.Fatal(err)
	}
	want := filepath.Join(dir, "agentsHud", "settings.toml")
	if got != want {
		t.Fatalf("path = %q, want %q", got, want)
	}
}

func TestLoadAgentWhitelistCreatesMissingSettings(t *testing.T) {
	path := filepath.Join(t.TempDir(), "agentsHud", "settings.toml")

	got, err := LoadAgentWhitelist(path)
	if err != nil {
		t.Fatal(err)
	}
	if got["claude"] != "claude" {
		t.Fatalf("generated whitelist claude = %q, want claude", got["claude"])
	}

	raw, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	content := string(raw)
	if !strings.Contains(content, "[agents]") || !strings.Contains(content, `"claude" = "claude"`) {
		t.Fatalf("generated settings missing built-in agents:\n%s", content)
	}

	reloaded, err := LoadAgentWhitelist(path)
	if err != nil {
		t.Fatal(err)
	}
	if reloaded["claude"] != "claude" {
		t.Fatalf("reloaded whitelist claude = %q, want claude", reloaded["claude"])
	}
}

func TestLoadAgentWhitelistDoesNotOverwriteExistingSettings(t *testing.T) {
	path := filepath.Join(t.TempDir(), "settings.toml")
	original := "[agents]\ncodex = \"custom-codex\"\n"
	if err := os.WriteFile(path, []byte(original), 0o600); err != nil {
		t.Fatal(err)
	}

	got, err := LoadAgentWhitelist(path)
	if err != nil {
		t.Fatal(err)
	}
	if got["codex"] != "custom-codex" {
		t.Fatalf("codex = %q, want custom-codex", got["codex"])
	}

	raw, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if string(raw) != original {
		t.Fatalf("existing settings changed:\n%s", raw)
	}
}
