package ui

import (
	"fmt"
	"strings"

	tea "charm.land/bubbletea/v2"
	"github.com/charmbracelet/x/ansi"

	"github.com/minnnnnng/rex-agents-tui/internal/agents"
)

const (
	kindHostHeader = iota
	kindHostDivider
	kindInfo
	kindSession
	kindProject
	kindAgent
)

const (
	infoTitle = iota
	infoDim
	infoWarn
)

type item struct {
	kind    int
	text    string
	detail  string
	status  string
	local   bool
	changes int
	icon    string
	info    int
	agent   agents.Agent
	note    bool
}

func containsFold(s, qLower string) bool {
	if qLower == "" {
		return true
	}
	if len(s) < len(qLower) {
		return false
	}
	for i := 0; i < len(s); i++ {
		if s[i] >= 0x80 {
			return strings.Contains(strings.ToLower(s), qLower)
		}
	}
	for i := 0; i < len(qLower); i++ {
		if qLower[i] >= 0x80 {
			return strings.Contains(strings.ToLower(s), qLower)
		}
	}
	n := len(qLower)
	for i := 0; i <= len(s)-n; i++ {
		match := true
		for j := 0; j < n; j++ {
			c := s[i+j]
			if c >= 'A' && c <= 'Z' {
				c += 'a' - 'A'
			}
			if c != qLower[j] {
				match = false
				break
			}
		}
		if match {
			return true
		}
	}
	return false
}

func agentMatches(a agents.Agent, hostLabel, qLower string) bool {
	return containsFold(a.Project, qLower) ||
		containsFold(a.Context, qLower) ||
		containsFold(a.Agent, qLower) ||
		containsFold(a.Title, qLower) ||
		containsFold(a.State, qLower) ||
		containsFold(a.Msg, qLower) ||
		containsFold(hostLabel, qLower)
}

func (m Model) visibleAgentCount() int {
	q := strings.ToLower(strings.TrimSpace(m.query))
	var hosts []*hostRuntime
	if m.hostTabs >= 0 && m.hostTabs < len(m.hosts) {
		hosts = m.hosts[m.hostTabs : m.hostTabs+1]
	} else {
		hosts = m.hosts
	}
	count := 0
	for _, hr := range hosts {
		if hr.host.Status == agents.StatusOffline || (hr.host.Status == agents.StatusConnecting && !hr.loaded) {
			continue
		}
		if q == "" {
			count += len(hr.agents)
			continue
		}
		for _, a := range hr.agents {
			if agentMatches(a, hr.host.Label, q) {
				count++
			}
		}
	}
	return count
}

func filterAgents(hr *hostRuntime, query string) []agents.Agent {
	q := strings.ToLower(strings.TrimSpace(query))
	if q == "" {
		return hr.agents
	}
	out := make([]agents.Agent, 0, len(hr.agents))
	for _, a := range hr.agents {
		if agentMatches(a, hr.host.Label, q) {
			out = append(out, a)
		}
	}
	return out
}

// View renders the full screen.
func (m Model) View() tea.View {
	view := tea.NewView(m.render())
	view.AltScreen = true
	return view
}

func (m Model) render() string {
	width, height := m.width, m.height
	if width <= 0 {
		width = 80
	}
	if height <= 0 {
		height = 24
	}

	header := m.headerLines(width)
	footer := m.footerLines(width)

	sel := m.selected
	items, total, selItem := m.buildItems(sel)
	if total == 0 {
		selItem = -1
	} else if sel >= total {
		for i := len(items) - 1; i >= 0; i-- {
			if items[i].kind == kindAgent {
				selItem = i
				break
			}
		}
	}

	avail := height - len(header) - len(footer)
	if avail < 1 {
		avail = 1
	}

	start := 0
	if selItem >= 0 {
		start = selItem
		budget := avail - itemHeight(items[selItem])
		for start > 0 {
			h := itemHeight(items[start-1])
			if h > budget {
				break
			}
			budget -= h
			start--
		}
	}

	var body []string
	for i := start; i < len(items) && len(body) < avail; i++ {
		itemLines := m.renderItem(items[i], i == selItem, width)
		if len(body)+len(itemLines) > avail {
			if len(body) == 0 {
				body = append(body, itemLines[:avail]...)
			}
			break
		}
		body = append(body, itemLines...)
	}

	lines := make([]string, 0, height)
	lines = append(lines, header...)
	lines = append(lines, body...)
	for len(lines) < height-len(footer) {
		lines = append(lines, "")
	}
	lines = append(lines, footer...)
	if len(lines) > height {
		lines = lines[:height]
	}
	for i := range lines {
		lines[i] = truncateLine(lines[i], width)
	}
	return strings.Join(lines, "\n")
}

func itemHeight(it item) int {
	if it.kind == kindHostDivider {
		return 2
	}
	if it.kind == kindAgent {
		if it.note {
			return 4
		}
		return 3
	}
	return 1
}

func (m Model) buildItems(sel int) (items []item, totalAgents, selectedItem int) {
	selectedItem = -1
	var hosts []*hostRuntime
	if m.hostTabs >= 0 && m.hostTabs < len(m.hosts) {
		hosts = []*hostRuntime{m.hosts[m.hostTabs]}
	} else {
		hosts = m.hosts
	}
	renderedHost := false
	for _, hr := range hosts {
		list := filterAgents(hr, m.query)
		if m.hostTabs < 0 && len(m.hosts) > 1 && hr.host.Status == agents.StatusOnline && len(list) == 0 {
			continue
		}
		if renderedHost {
			items = append(items, item{kind: kindHostDivider})
		}
		renderedHost = true
		showHeader := len(m.hosts) > 1 || hr.host.Status != agents.StatusOnline
		if showHeader {
			items = append(items, item{kind: kindHostHeader, text: hr.host.Label, status: hr.host.Status, local: hr.host.Local})
		}
		switch hr.host.Status {
		case agents.StatusOffline:
			items = append(items, item{kind: kindInfo, info: infoWarn, icon: m.icons.serverOff, text: "Rex couldn't reach " + hr.host.Label})
			if hr.host.Error != "" {
				items = append(items, item{kind: kindInfo, info: infoDim, text: hr.host.Error})
			}
			continue
		case agents.StatusConnecting:
			if !hr.loaded {
				items = append(items, item{kind: kindInfo, info: infoDim, icon: m.icons.sync, text: "Connecting to " + hr.host.Label + " through Rex…"})
				continue
			}
		}
		if len(list) == 0 {
			title := "No coding agents running"
			sub := "Launch pi, claude, or codex in any Rex pane."
			icon := m.icons.robot
			if m.query != "" {
				title = "No matching agents"
				sub = "Try another project, agent, or host."
				icon = m.icons.magnify
			} else if showHeader {
				title = "No running agents on " + hr.host.Label
			}
			items = append(items, item{kind: kindInfo, info: infoTitle, icon: icon, text: title})
			if sub != "" {
				items = append(items, item{kind: kindInfo, info: infoDim, text: sub})
			}
			continue
		}

		type projectGroup struct {
			project       string
			branch        string
			branchChanges int
			agents        []agents.Agent
		}
		type sessionGroup struct {
			label     string
			projects  []*projectGroup
			byProject map[string]*projectGroup
		}
		var sessions []*sessionGroup
		bySession := map[string]*sessionGroup{}
		for _, a := range list {
			key := a.SessionID
			if key == "" {
				key = a.ID
			}
			sg := bySession[key]
			if sg == nil {
				label := a.SessionLabel
				if label == "" {
					label = a.SessionID
				}
				sg = &sessionGroup{
					label:     label,
					byProject: map[string]*projectGroup{},
				}
				bySession[key] = sg
				sessions = append(sessions, sg)
			}
			projectKey := a.Project
			g := sg.byProject[projectKey]
			if g == nil {
				g = &projectGroup{project: a.Project, branch: a.Branch, branchChanges: a.BranchChanges}
				sg.byProject[projectKey] = g
				sg.projects = append(sg.projects, g)
			}
			if g.branch == "" {
				g.branch = a.Branch
			}
			if a.BranchChanges > g.branchChanges {
				g.branchChanges = a.BranchChanges
			}
			g.agents = append(g.agents, a)
		}
		for _, sg := range sessions {
			items = append(items, item{kind: kindSession, text: sg.label})
			for _, g := range sg.projects {
				items = append(items, item{kind: kindProject, text: g.project, detail: g.branch, changes: g.branchChanges})
				for _, a := range g.agents {
					it := item{kind: kindAgent, agent: a}
					if (a.State == "blocked" || a.State == "error") && a.Msg != "" {
						it.note = true
					}
					if totalAgents == sel {
						selectedItem = len(items)
					}
					totalAgents++
					items = append(items, it)
				}
			}
		}
	}
	if len(items) == 0 {
		if m.query != "" {
			items = append(items,
				item{kind: kindInfo, info: infoTitle, icon: m.icons.magnify, text: "No matching agents"},
				item{kind: kindInfo, info: infoDim, text: "Try another project, agent, or host."},
			)
		} else {
			items = append(items,
				item{kind: kindInfo, info: infoTitle, icon: m.icons.robot, text: "No coding agents running"},
				item{kind: kindInfo, info: infoDim, text: "Launch pi, claude, or codex in any Rex pane."},
			)
		}
	}
	return items, totalAgents, selectedItem
}

func (m Model) renderItem(it item, selected bool, width int) []string {
	switch it.kind {
	case kindHostHeader:
		line := " " + m.styles.host.Render(withIcon(m.icons.host(it.local, it.status), it.text))
		switch it.status {
		case agents.StatusOffline:
			line += " " + m.styles.err.Render("offline")
		case agents.StatusConnecting:
			line += " " + m.styles.muted.Render("connecting…")
		}
		return []string{line}

	case kindHostDivider:
		return []string{m.styles.muted.Render(strings.Repeat("╌", width)), ""}

	case kindInfo:
		style := m.styles.title
		switch it.info {
		case infoDim:
			style = m.styles.muted
		case infoWarn:
			style = m.styles.warn
		}
		return []string{" " + style.Render(withIcon(it.icon, it.text))}

	case kindSession:
		return []string{" " + m.styles.muted.Render(it.text)}

	case kindProject:
		line := " " + m.styles.folder.Render(m.icons.folder) + " " + m.styles.project.Render(it.text)
		if it.detail != "" {
			line += " " + m.styles.muted.Render(withIcon(m.icons.branch, it.detail))
			if it.changes > 0 {
				line += " " + m.styles.warn.Render(fmt.Sprintf("±%d", it.changes))
			} else {
				line += " " + m.styles.done.Render("clean")
			}
		}
		return []string{line}

	case kindAgent:
		a := it.agent
		frame := spinnerFrames[m.spinner%len(spinnerFrames)]
		title := a.Title
		if title == "" || title == a.Agent {
			title = displayAgent(a.Agent)
		}
		innerWidth := width - 5
		if innerWidth < 10 {
			innerWidth = 10
		}
		maxTitleWidth := innerWidth / 2
		if maxTitleWidth < 1 {
			maxTitleWidth = 1
		}
		titleText := truncateLine(withIcon(m.icons.agent(a.Agent), title), maxTitleWidth)
		left := m.styles.agentTitle.Render(titleText)
		if a.IsCurrent {
			left += m.styles.here.Render("  " + withIcon(m.icons.mapMarker, "here"))
		}
		right := m.pillStyled(a, frame)
		content := []string{twoColumnStyled(left, right, innerWidth)}
		if it.note {
			note := m.styles.note.Render(withIcon(m.icons.alert, a.Msg))
			content = append(content, padRight(note, innerWidth))
		}
		border := m.styles.cardBorder
		switch {
		case selected:
			border = m.styles.cardBorderSelected
		case a.State == "blocked":
			border = m.styles.cardBorderBlocked
		case a.State == "error":
			border = m.styles.cardBorderError
		}
		side := border.Render("│")
		lines := []string{" " + border.Render("╭"+strings.Repeat("─", innerWidth+2)+"╮")}
		for _, c := range content {
			lines = append(lines, " "+side+" "+padRight(c, innerWidth)+" "+side)
		}
		lines = append(lines, " "+border.Render("╰"+strings.Repeat("─", innerWidth+2)+"╯"))
		return lines
	}
	return nil
}

func (m Model) headerLines(width int) []string {
	lines := []string{twoColumnStyled(" "+m.styles.title.Render(withIcon(m.icons.robot, "Agents")), m.counters(), width)}
	if len(m.hosts) > 1 || m.anyHostNotOnline() {
		lines = append(lines, m.tabsLine())
	}
	if m.input {
		innerWidth := width - 5
		if innerWidth < 10 {
			innerWidth = 10
		}
		border := m.styles.accent
		text := m.styles.accent.Render(m.icons.magnify+" ") + m.query + m.styles.accent.Render("▏")
		text = padRight(truncateLine(text, innerWidth), innerWidth)
		lines = append(lines,
			" "+border.Render("╭"+strings.Repeat("─", innerWidth+2)+"╮"),
			" "+border.Render("│")+" "+text+" "+border.Render("│"),
			" "+border.Render("╰"+strings.Repeat("─", innerWidth+2)+"╯"),
		)
	} else if m.query != "" {
		lines = append(lines, m.styles.muted.Render("filter: ")+m.query+m.styles.muted.Render("  (esc clears)"))
	}
	for i := range lines {
		lines[i] = truncateLine(lines[i], width)
	}
	return lines
}

func (m Model) footerLines(width int) []string {
	var lines []string
	if m.notice != "" {
		style := m.styles.muted
		text := withIcon(m.icons.info, m.notice)
		if m.noticeWarn {
			style = m.styles.warn
			text = withIcon(m.icons.alert, m.notice)
		}
		lines = append(lines, truncateLine(style.Render(text), width))
	}
	help := "j/k move · enter jump · / filter · tab host · r refresh · q quit"
	if m.input {
		help = "type to filter · enter apply · esc clear"
	} else if m.query != "" {
		help = "j/k move · enter jump · / edit filter · esc clear · tab host · q quit"
	}
	if m.icons.nerd && !m.input {
		if m.query != "" {
			help = "j/k move · enter jump · " + m.icons.magnify + " / edit filter · esc clear · " + m.icons.keyboard + " tab host · q quit"
		} else {
			help = "j/k move · enter jump · " + m.icons.magnify + " / filter · " + m.icons.keyboard + " tab host · " + m.icons.refresh + " r refresh · q quit"
		}
	}
	lines = append(lines, truncateLine(m.styles.muted.Render(help), width))
	return lines
}

func (m Model) allAgents() []agents.Agent {
	var out []agents.Agent
	for _, hr := range m.hosts {
		out = append(out, hr.agents...)
	}
	return out
}

func (m Model) counters() string {
	c := agents.Count(m.allAgents())
	frame := spinnerFrames[m.spinner%len(spinnerFrames)]
	var parts []string
	if c.Blocked > 0 {
		parts = append(parts, m.styles.blocked.Render(fmt.Sprintf("%s %d", m.icons.attention, c.Blocked)))
	}
	if c.Done > 0 {
		parts = append(parts, m.styles.done.Render(fmt.Sprintf("%s %d", m.icons.checkCircle, c.Done)))
	}
	if c.Working > 0 {
		parts = append(parts, m.styles.working.Render(fmt.Sprintf("%s %d", frame, c.Working)))
	}
	if len(parts) == 0 {
		parts = append(parts, m.styles.muted.Render(withIcon(m.icons.clock, fmt.Sprintf("%d idle", c.Total))))
	}
	return strings.Join(parts, "  ")
}

func (m Model) anyHostNotOnline() bool {
	for _, hr := range m.hosts {
		if hr.host.Status != agents.StatusOnline {
			return true
		}
	}
	return false
}

func (m Model) tabsLine() string {
	var tabs []string
	allLabel := withIcon(m.icons.list, "All")
	if m.hostTabs < 0 {
		tabs = append(tabs, m.styles.tabActive.Render(" "+allLabel+" "))
	} else {
		tabs = append(tabs, m.styles.tab.Render(" "+allLabel+" "))
	}
	for i, hr := range m.hosts {
		label := hr.host.Label
		switch hr.host.Status {
		case agents.StatusOffline:
			label += " offline"
		case agents.StatusConnecting:
			label += " …"
		}
		label = withIcon(m.icons.host(hr.host.Local, hr.host.Status), label)
		text := " " + label + " "
		switch {
		case m.hostTabs == i:
			tabs = append(tabs, m.styles.tabActive.Render(text))
		case hr.host.Status == agents.StatusOffline:
			tabs = append(tabs, m.styles.err.Render(text))
		default:
			tabs = append(tabs, m.styles.tab.Render(text))
		}
	}
	return strings.Join(tabs, " ")
}

func displayAgent(agent string) string {
	if agent == "pi" {
		return "Pi"
	}
	return agent
}

func (m Model) pillPlainText(a agents.Agent, frame string) string {
	switch a.State {
	case "blocked":
		return withIcon(m.icons.lock, "Blocked")
	case "error":
		return withIcon(m.icons.closeCircle, "Error")
	case "done":
		return withIcon(m.icons.checkCircle, "Done")
	case "working":
		if a.Progress != nil {
			return frame + fmt.Sprintf(" %d%%", *a.Progress)
		}
		return frame + " Working"
	case "idle":
		return withIcon(m.icons.clock, "Idle")
	default:
		return withIcon(m.icons.helpCircle, "Unknown")
	}
}

func (m Model) pillStyled(a agents.Agent, frame string) string {
	text := m.pillPlainText(a, frame)
	switch a.State {
	case "blocked":
		pill := m.styles.blockedPill.Render(text)
		if m.icons.pillLeft != "" && m.icons.pillRight != "" {
			return m.styles.blockedPillCap.Render(m.icons.pillLeft) + pill + m.styles.blockedPillCap.Render(m.icons.pillRight)
		}
		return pill
	case "error":
		return m.styles.err.Render(text)
	case "done":
		return m.styles.done.Render(text)
	case "working":
		return m.styles.working.Render(text)
	default:
		return m.styles.muted.Render(text)
	}
}

func truncateLine(s string, width int) string {
	if width <= 0 || ansi.StringWidth(s) <= width {
		return s
	}
	return ansi.Truncate(s, width, "…")
}

func twoColumnStyled(left, right string, width int) string {
	lw, rw := ansi.StringWidth(left), ansi.StringWidth(right)
	maxRight := width - lw - 1
	if maxRight < 1 {
		maxRight = 1
	}
	if rw > maxRight {
		right = ansi.Truncate(right, maxRight, "…")
		rw = ansi.StringWidth(right)
	}
	gap := width - lw - rw
	if gap < 1 {
		gap = 1
	}
	return left + strings.Repeat(" ", gap) + right
}

func padRight(s string, width int) string {
	w := ansi.StringWidth(s)
	if w > width {
		return ansi.Truncate(s, width, "…")
	}
	if w == width {
		return s
	}
	return s + strings.Repeat(" ", width-w)
}
