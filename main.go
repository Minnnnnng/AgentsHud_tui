package main

import (
	"context"
	"flag"
	"fmt"
	"os"
	"sync"
	"time"

	tea "charm.land/bubbletea/v2"

	"github.com/minnnnnng/rex-agents-tui/internal/agents"
	"github.com/minnnnnng/rex-agents-tui/internal/rex"
	"github.com/minnnnnng/rex-agents-tui/internal/ui"
)

func main() {
	statusline := flag.Bool("statusline", false, "print a one-line summary and exit (for tmux status-right)")
	noRemote := flag.Bool("no-remote", false, "only watch the local Rex server")
	interval := flag.Duration("interval", 5*time.Second, "refresh interval")
	noIcons := flag.Bool("no-icons", false, "use plain glyphs instead of Nerd Font icons")
	flag.Parse()

	bin := rex.Locate()
	if bin == "" {
		fmt.Fprintln(os.Stderr, "rex CLI not found: install rex or set REX_BIN")
		os.Exit(1)
	}
	cli := rex.CLI{Bin: bin}
	agentWhitelist, err := agents.LoadAgentWhitelist("")
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	eng := agents.NewEngine(cli, *noRemote, agentWhitelist)

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	hosts := eng.Hosts(ctx)
	if *statusline {
		fmt.Println(agents.FormatStatusline(collectAll(ctx, eng, hosts)))
		return
	}

	events := agents.WatchEvents(ctx, cli)
	model := ui.NewModel(ctx, eng, hosts, *interval, events)
	if *noIcons {
		model = model.WithIcons(false)
	}
	program := tea.NewProgram(model)
	if _, err := program.Run(); err != nil {
		fmt.Fprintln(os.Stderr, err)
		cancel()
		os.Exit(1)
	}
	cancel()
}

func collectAll(ctx context.Context, eng *agents.Engine, hosts []agents.Host) []agents.Agent {
	results := make([][]agents.Agent, len(hosts))
	var wg sync.WaitGroup
	for i, h := range hosts {
		wg.Add(1)
		go func(i int, h agents.Host) {
			defer wg.Done()
			timeout := 4 * time.Second
			if !h.Local {
				timeout = 6 * time.Second
			}
			list, err := eng.Collect(ctx, h, timeout)
			if err == nil {
				results[i] = list
			}
		}(i, h)
	}
	wg.Wait()
	var out []agents.Agent
	for _, list := range results {
		out = append(out, list...)
	}
	return out
}
