package agents

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"

	toml "github.com/pelletier/go-toml/v2"
)

type settingsFile struct {
	Agents map[string]string `toml:"agents"`
}

// LoadAgentWhitelist reads path, or the default settings path when path is
// empty. A missing file is created from the built-in whitelist.
func LoadAgentWhitelist(path string) (map[string]string, error) {
	if path == "" {
		var err error
		path, err = defaultSettingsPath()
		if err != nil {
			return nil, err
		}
	}

	raw, err := os.ReadFile(path)
	if errors.Is(err, fs.ErrNotExist) {
		return createDefaultSettings(path)
	}
	if err != nil {
		return nil, fmt.Errorf("read agent settings %s: %w", path, err)
	}

	var settings settingsFile
	if err := toml.Unmarshal(raw, &settings); err != nil {
		return nil, fmt.Errorf("decode agent settings %s: %w", path, err)
	}

	whitelist := defaultAgentWhitelist()
	for rawName, canonical := range settings.Agents {
		name := normalizeProcToken(rawName)
		agent := strings.ToLower(strings.TrimSpace(canonical))
		if name == "" || agent == "" {
			return nil, fmt.Errorf("agent settings %s: empty name or agent for %q", path, rawName)
		}
		whitelist[name] = agent
	}
	return whitelist, nil
}

func defaultSettingsPath() (string, error) {
	if dir := os.Getenv("XDG_CONFIG_HOME"); dir != "" {
		return filepath.Join(dir, "agentsHud", "settings.toml"), nil
	}
	home, err := os.UserHomeDir()
	if err != nil {
		return "", fmt.Errorf("locate agent settings: %w", err)
	}
	return filepath.Join(home, ".config", "agentsHud", "settings.toml"), nil
}

func createDefaultSettings(path string) (map[string]string, error) {
	whitelist := defaultAgentWhitelist()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return nil, fmt.Errorf("create agent settings directory %s: %w", filepath.Dir(path), err)
	}

	file, err := os.OpenFile(path, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o600)
	if errors.Is(err, fs.ErrExist) {
		return whitelist, nil
	}
	if err != nil {
		return nil, fmt.Errorf("create agent settings %s: %w", path, err)
	}
	defer file.Close()

	if err := writeDefaultSettings(file, whitelist); err != nil {
		return nil, fmt.Errorf("write agent settings %s: %w", path, err)
	}
	return whitelist, nil
}

func writeDefaultSettings(file *os.File, whitelist map[string]string) error {
	if _, err := file.WriteString(`# Rex Agents TUI whitelist settings.
# key: process name or program_status app name
# value: canonical agent name displayed by the TUI
# Add a custom agent by adding a mapping, for example:
# my-agent = "myagent"

[agents]
`); err != nil {
		return err
	}

	names := make([]string, 0, len(whitelist))
	for name := range whitelist {
		names = append(names, name)
	}
	sort.Strings(names)
	for _, name := range names {
		if _, err := fmt.Fprintf(file, "%s = %s\n", strconv.Quote(name), strconv.Quote(whitelist[name])); err != nil {
			return err
		}
	}
	return nil
}
