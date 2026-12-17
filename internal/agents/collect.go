package agents

import (
	"context"
	_ "embed"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"strings"
	"sync"
	"time"

	"github.com/minnnnnng/rex-agents-tui/internal/rex"
)

//go:embed collect.lua
var collectScript string

// Engine talks to the local Rex server and configured remote hosts.
type Engine struct {
	CLI            rex.CLI
	LocalName      string
	LocalLabel     string
	NoRemote       bool
	AgentWhitelist map[string]string
	localNameOnce  sync.Once
}

func NewEngine(cli rex.CLI, noRemote bool, agentWhitelist map[string]string) *Engine {
	if agentWhitelist == nil {
		agentWhitelist = defaultAgentWhitelist()
	}
	return &Engine{
		CLI:            cli,
		LocalLabel:     localHostLabel(),
		NoRemote:       noRemote,
		AgentWhitelist: agentWhitelist,
	}
}

func (e *Engine) localComputerName() string {
	e.localNameOnce.Do(func() {
		if e.LocalName == "" {
			e.LocalName = readLocalComputerName()
		}
	})
	return e.LocalName
}

func localHostLabel() string {
	name, err := os.Hostname()
	if err != nil || name == "" {
		return "local"
	}
	if strings.HasSuffix(name, ".local") {
		name = strings.TrimSuffix(name, ".local")
	}
	if name == "" {
		return "local"
	}
	return name
}

func readLocalComputerName() string {
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, "scutil", "--get", "ComputerName")
	cmd.WaitDelay = 500 * time.Millisecond
	out, err := cmd.Output()
	if err == nil {
		if name := strings.TrimSpace(string(out)); name != "" {
			return name
		}
	}
	return localHostLabel()
}

type hostsResponse struct {
	Hosts flexList[hostWrapper] `json:"hosts"`
}

type hostWrapper struct {
	Host *hostRecord `json:"host"`
}

type hostRecord struct {
	ID    string `json:"id"`
	Label string `json:"label"`
}

// Hosts returns the local server first, then configured remote hosts.
func (e *Engine) Hosts(ctx context.Context) []Host {
	hosts := []Host{{
		ID:     "local",
		Label:  e.LocalLabel,
		Server: "",
		Local:  true,
		Status: StatusOnline,
	}}
	if e.NoRemote {
		return hosts
	}
	out, _, err := e.CLI.RunFor(ctx, "", 4*time.Second, "hosts", "--json")
	if err != nil {
		return hosts
	}
	var resp hostsResponse
	if err := json.Unmarshal(out, &resp); err != nil {
		return hosts
	}
	seen := map[string]bool{"local": true, e.LocalLabel: true}
	for _, wrapper := range resp.Hosts {
		if wrapper.Host == nil {
			continue
		}
		label := strings.TrimSpace(wrapper.Host.Label)
		if label == "" {
			label = strings.TrimSpace(wrapper.Host.ID)
		}
		if label == "" || seen[label] {
			continue
		}
		seen[label] = true
		hosts = append(hosts, Host{
			ID:     label,
			Label:  label,
			Server: label,
			Local:  false,
			Status: StatusConnecting,
		})
	}
	return hosts
}

// Collect fetches all running coding agents on one host.
func (e *Engine) Collect(ctx context.Context, host Host, timeout time.Duration) ([]Agent, error) {
	out, _, err := e.CLI.RunFor(ctx, host.Server, timeout, "do", "-e", collectScript, "--json")
	if err != nil {
		return nil, err
	}
	var data collectOutput
	if err := json.Unmarshal(out, &data); err != nil {
		return nil, fmt.Errorf("decode rex output: %w", err)
	}
	return ResolveAgents(data, host, e.AgentWhitelist), nil
}
