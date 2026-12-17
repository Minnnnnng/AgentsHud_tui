package ui

import (
	"context"
	"time"

	tea "charm.land/bubbletea/v2"

	"github.com/minnnnnng/rex-agents-tui/internal/agents"
)

type hostRuntime struct {
	host     agents.Host
	agents   []agents.Agent
	failures int
	inflight bool
	pending  bool
	cold     bool
	loaded   bool
}

// Model is the Bubble Tea model for the agents TUI.
type Model struct {
	ctx           context.Context
	eng           *agents.Engine
	interval      time.Duration
	hosts         []*hostRuntime
	hostTabs      int // -1 = all hosts, else index into hosts
	query         string
	input         bool
	selected      int
	width         int
	height        int
	spinner       int
	spinnerActive bool
	notice        string
	noticeWarn    bool
	noticeSeq     int
	events        <-chan struct{}
	jumping       bool
	styles        styles
	icons         iconSet
}

type hostResultMsg struct {
	hostID string
	agents []agents.Agent
	err    string
}

type eventSignalMsg struct{}
type refreshTickMsg time.Time
type spinnerTickMsg time.Time
type noticeClearMsg struct{ seq int }

type jumpDoneMsg struct {
	notice  string
	warning bool
}

// NewModel builds the initial model from discovered hosts.
func NewModel(ctx context.Context, eng *agents.Engine, hosts []agents.Host, interval time.Duration, events <-chan struct{}) Model {
	if interval <= 0 {
		interval = 5 * time.Second
	}
	runtimes := make([]*hostRuntime, 0, len(hosts))
	for _, h := range hosts {
		runtimes = append(runtimes, &hostRuntime{host: h, cold: !h.Local})
	}
	return Model{
		ctx:      ctx,
		eng:      eng,
		interval: interval,
		hosts:    runtimes,
		hostTabs: -1,
		width:    80,
		styles:   newStyles(true),
		icons:    nerdIcons,
		height:   24,
		events:   events,
	}
}

// WithIcons selects Nerd Font icons (true) or the plain glyph fallback (false).
func (m Model) WithIcons(enabled bool) Model {
	if enabled {
		m.icons = nerdIcons
	} else {
		m.icons = plainIcons
	}
	return m
}

func (m Model) Init() tea.Cmd {
	var cmds []tea.Cmd
	for _, hr := range m.hosts {
		if c := m.startCollect(hr); c != nil {
			cmds = append(cmds, c)
		}
	}
	cmds = append(cmds, tea.RequestBackgroundColor, waitEventCmd(m.events), m.ensureSpinner(), m.refreshTick())
	return tea.Batch(cmds...)
}

func (m *Model) startCollect(hr *hostRuntime) tea.Cmd {
	if hr.inflight {
		return nil
	}
	hr.inflight = true
	hr.pending = false
	host := hr.host
	timeout := 4 * time.Second
	if !host.Local {
		if hr.cold {
			timeout = 15 * time.Second
		} else {
			timeout = 6 * time.Second
		}
	}
	ctx := m.ctx
	eng := m.eng
	return func() tea.Msg {
		list, err := eng.Collect(ctx, host, timeout)
		msg := hostResultMsg{hostID: host.ID, agents: list}
		if err != nil {
			msg.err = err.Error()
		}
		return msg
	}
}

func (m *Model) trigger(hr *hostRuntime, queueIfBusy bool) tea.Cmd {
	if hr.inflight {
		if queueIfBusy {
			hr.pending = true
		}
		return nil
	}
	return m.startCollect(hr)
}

func (m *Model) localHost() *hostRuntime {
	for _, hr := range m.hosts {
		if hr.host.Local {
			return hr
		}
	}
	return nil
}

func (m *Model) hostByID(id string) *hostRuntime {
	for _, hr := range m.hosts {
		if hr.host.ID == id {
			return hr
		}
	}
	return nil
}

func (m Model) hasWorkingAgent() bool {
	for _, hr := range m.hosts {
		for _, a := range hr.agents {
			if a.State == "working" {
				return true
			}
		}
	}
	return false
}

func (m *Model) ensureSpinner() tea.Cmd {
	if m.spinnerActive || !m.hasWorkingAgent() {
		return nil
	}
	m.spinnerActive = true
	return m.spinnerTick()
}

func (m *Model) setNotice(text string, warn bool, ttl time.Duration) tea.Cmd {
	m.notice = text
	m.noticeWarn = warn
	m.noticeSeq++
	if text == "" || ttl <= 0 {
		return nil
	}
	seq := m.noticeSeq
	return tea.Tick(ttl, func(time.Time) tea.Msg {
		return noticeClearMsg{seq: seq}
	})
}

func (m Model) spinnerTick() tea.Cmd {
	return tea.Tick(100*time.Millisecond, func(t time.Time) tea.Msg { return spinnerTickMsg(t) })
}

func (m Model) refreshTick() tea.Cmd {
	return tea.Tick(m.interval, func(t time.Time) tea.Msg { return refreshTickMsg(t) })
}

func waitEventCmd(ch <-chan struct{}) tea.Cmd {
	if ch == nil {
		return nil
	}
	return func() tea.Msg {
		if _, ok := <-ch; !ok {
			return nil
		}
		return eventSignalMsg{}
	}
}

func (m Model) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		m.width, m.height = msg.Width, msg.Height
		return m, nil

	case spinnerTickMsg:
		if !m.hasWorkingAgent() {
			m.spinnerActive = false
			return m, nil
		}
		m.spinner++
		return m, m.spinnerTick()

	case noticeClearMsg:
		if msg.seq == m.noticeSeq {
			m.notice = ""
		}
		return m, nil

	case refreshTickMsg:
		var cmds []tea.Cmd
		for _, hr := range m.hosts {
			if !hr.host.Local && m.eng.NoRemote {
				continue
			}
			if c := m.trigger(hr, false); c != nil {
				cmds = append(cmds, c)
			}
		}
		cmds = append(cmds, m.refreshTick())
		return m, tea.Batch(cmds...)

	case eventSignalMsg:
		var cmd tea.Cmd
		if local := m.localHost(); local != nil {
			cmd = m.trigger(local, true)
		}
		return m, tea.Batch(cmd, waitEventCmd(m.events))

	case hostResultMsg:
		hr := m.hostByID(msg.hostID)
		if hr == nil {
			return m, nil
		}
		hr.inflight = false
		if msg.err != "" {
			hr.failures++
			hr.host.Error = msg.err
			offline := hr.failures >= 2 || hr.host.Local
			if offline {
				hr.host.Status = agents.StatusOffline
				hr.agents = nil
			}
		} else {
			hr.failures = 0
			hr.cold = false
			hr.loaded = true
			hr.host.Status = agents.StatusOnline
			hr.host.Error = ""
			hr.agents = msg.agents
		}
		var cmd tea.Cmd
		if hr.pending {
			hr.pending = false
			cmd = m.startCollect(hr)
		}
		spinCmd := m.ensureSpinner()
		m.clampSelection()
		return m, tea.Batch(cmd, spinCmd)

	case jumpDoneMsg:
		m.jumping = false
		noticeCmd := m.setNotice(msg.notice, msg.warning, 6*time.Second)
		cmds := []tea.Cmd{noticeCmd}
		for _, hr := range m.hosts {
			if !hr.host.Local && m.eng.NoRemote {
				continue
			}
			if c := m.trigger(hr, false); c != nil {
				cmds = append(cmds, c)
			}
		}
		return m, tea.Batch(cmds...)

	case tea.BackgroundColorMsg:
		m.styles = newStyles(msg.IsDark())
		return m, nil

	case tea.KeyPressMsg:
		return m.handleKey(msg)
	}
	return m, nil
}

func (m Model) handleKey(msg tea.KeyPressMsg) (tea.Model, tea.Cmd) {
	if m.input {
		switch msg.String() {
		case "esc":
			m.input = false
			m.query = ""
			m.selected = 0
		case "enter":
			m.input = false
		case "backspace":
			if r := []rune(m.query); len(r) > 0 {
				m.query = string(r[:len(r)-1])
				m.selected = 0
			}
		case "ctrl+u":
			m.query = ""
			m.selected = 0
		default:
			if msg.Text != "" {
				m.query += msg.Text
				m.selected = 0
			}
		}
		return m, nil
	}

	switch msg.String() {
	case "ctrl+c", "q":
		return m, tea.Quit
	case "up", "k":
		if m.selected > 0 {
			m.selected--
		}
	case "down", "j":
		m.selected++
		m.clampSelection()
	case "g":
		m.selected = 0
	case "G":
		if n := m.visibleAgentCount(); n > 0 {
			m.selected = n - 1
		}
	case "/":
		m.input = true
	case "esc":
		if m.query != "" {
			m.query = ""
			m.selected = 0
		}
	case "tab", "]":
		m.cycleHost(1)
	case "shift+tab", "[":
		m.cycleHost(-1)
	case "r":
		var cmds []tea.Cmd
		for _, hr := range m.hosts {
			if !hr.host.Local && m.eng.NoRemote {
				continue
			}
			if c := m.trigger(hr, false); c != nil {
				cmds = append(cmds, c)
			}
		}
		return m, tea.Batch(cmds...)
	case "enter":
		if m.jumping {
			return m, nil
		}
		target, ok := m.selectedAgent()
		if !ok {
			return m, nil
		}
		return m.startJump(target)
	}
	return m, nil
}

func (m Model) startJump(target agents.Agent) (tea.Model, tea.Cmd) {
	if m.jumping {
		return m, nil
	}
	m.jumping = true
	noticeCmd := m.setNotice("Jumping to "+target.Project+"…", false, 8*time.Second)
	ctx := m.ctx
	eng := m.eng
	return m, tea.Batch(noticeCmd, func() tea.Msg {
		notice, warning := eng.Jump(ctx, target)
		return jumpDoneMsg{notice: notice, warning: warning}
	})
}

func (m *Model) cycleHost(delta int) {
	n := len(m.hosts)
	if n <= 1 {
		return
	}
	cur := m.hostTabs + 1 // 0 = all, 1..n = host index+1
	cur = (cur + delta + n + 1) % (n + 1)
	m.hostTabs = cur - 1
	m.selected = 0
}

func (m *Model) visibleAgents() []agents.Agent {
	items, _, _ := m.buildItems(m.selected)
	var out []agents.Agent
	for _, it := range items {
		if it.kind == kindAgent {
			out = append(out, it.agent)
		}
	}
	return out
}

func (m *Model) clampSelection() {
	n := m.visibleAgentCount()
	if n == 0 {
		m.selected = 0
		return
	}
	if m.selected >= n {
		m.selected = n - 1
	}
	if m.selected < 0 {
		m.selected = 0
	}
}

func (m *Model) selectedAgent() (agents.Agent, bool) {
	list := m.visibleAgents()
	if len(list) == 0 {
		return agents.Agent{}, false
	}
	idx := m.selected
	if idx >= len(list) {
		idx = len(list) - 1
	}
	if idx < 0 {
		idx = 0
	}
	return list[idx], true
}
