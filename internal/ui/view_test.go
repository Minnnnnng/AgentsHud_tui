package ui

import (
	"context"
	"image/color"
	"strings"
	"testing"

	tea "charm.land/bubbletea/v2"
	lipgloss "charm.land/lipgloss/v2"
	"github.com/charmbracelet/x/ansi"

	"github.com/minnnnnng/rex-agents-tui/internal/agents"
)

func testModel() Model {
	hosts := []agents.Host{
		{ID: "local", Label: "laptop", Local: true, Status: agents.StatusOnline},
		{ID: "build-box", Label: "build-box", Server: "build-box", Status: agents.StatusOnline},
	}
	m := NewModel(context.Background(), nil, hosts, 0, nil)
	m.width, m.height = 100, 30
	m.hosts[0].loaded = true
	m.hosts[1].loaded = true
	m.hosts[0].agents = []agents.Agent{
		{
			ID: "local|s1|b1", HostID: "local", HostLabel: "laptop", Local: true,
			SessionID: "s1", SessionLabel: "auth session", WindowID: "w1", BlockID: "b1",
			Project: "api-server", Context: "auth", Branch: "main", BranchChanges: 2, Agent: "claude",
			Title: "review PR", State: "blocked", Kind: "permission",
			Msg: "Allow git push?", IsCurrent: true,
		},
		{
			ID: "local|s1|b2", HostID: "local", HostLabel: "laptop", Local: true,
			SessionID: "s1", SessionLabel: "auth session", WindowID: "w1", BlockID: "b2",
			Project: "api-server", Context: "auth", Branch: "main", BranchChanges: 2, Agent: "codex",
			Title: "write tests", State: "working", Progress: new(42),
		},
	}
	m.hosts[1].agents = []agents.Agent{
		{
			ID: "build-box|s2|b3", HostID: "build-box", HostLabel: "build-box",
			SessionID: "s2", SessionLabel: "training session", WindowID: "w2", BlockID: "b3",
			Project: "ml-worker", Branch: "release", BranchChanges: 0, Agent: "pi", Title: "train model", State: "done",
		},
	}
	return m
}

func stripANSI(s string) string { return ansi.Strip(s) }

func TestViewRendersGroupsAndCounters(t *testing.T) {
	m := testModel()
	out := stripANSI(m.View().Content)

	for _, want := range []string{
		"\U000F06A9 Agents", "\U000F0026 1", "\U000F05E0 1", "⠋ 1",
		"All", "laptop", "build-box",
		"auth session", "\U000F024B api-server", "auth", "\U000F0AE2 review PR", "Blocked", "\U000F0026 Allow git push?",
		"\U000F0169 write tests", "42%",
		"\U000F03FF train model", "Done",
		"╭", "╰", "│",
	} {
		if !strings.Contains(out, want) {
			t.Errorf("View missing %q:\n%s", want, out)
		}
	}
	for _, line := range strings.Split(out, "\n") {
		if w := ansi.StringWidth(stripANSI(line)); w > 100 {
			t.Errorf("line width %d exceeds 100: %q", w, line)
		}
	}
}

func TestViewSelectionMovesWithKeys(t *testing.T) {
	m := testModel()
	// Initial selection is the first agent across hosts: claude.
	sel, ok := m.selectedAgent()
	if !ok || sel.Title != "review PR" {
		t.Fatalf("initial selection = %+v", sel)
	}

	next, _ := m.Update(tea.KeyPressMsg{Code: tea.KeyDown})
	m2 := next.(Model)
	sel, _ = m2.selectedAgent()
	if sel.Title != "write tests" {
		t.Fatalf("after down selection = %q", sel.Title)
	}

	next, _ = m2.Update(tea.KeyPressMsg{Code: tea.KeyDown})
	m3 := next.(Model)
	sel, _ = m3.selectedAgent()
	if sel.Title != "train model" {
		t.Fatalf("after second down selection = %q", sel.Title)
	}

	// Clamps at the end.
	next, _ = m3.Update(tea.KeyPressMsg{Code: tea.KeyDown})
	m4 := next.(Model)
	sel, _ = m4.selectedAgent()
	if sel.Title != "train model" {
		t.Fatalf("clamped selection = %q", sel.Title)
	}
}

func TestFilterAndHostTabs(t *testing.T) {
	m := testModel()
	m.query = "write"
	out := stripANSI(m.View().Content)
	if !strings.Contains(out, "write tests") {
		t.Error("filtered view should contain matching agent")
	}
	if strings.Contains(out, "review PR") || strings.Contains(out, "train model") {
		t.Error("filtered view should hide non-matching agents")
	}

	m = testModel()
	m.hostTabs = 1 // build-box only
	out = stripANSI(m.View().Content)
	if !strings.Contains(out, "train model") || strings.Contains(out, "review PR") {
		t.Error("host filter should show only build-box agents")
	}

	m.cycleHost(1)
	if m.hostTabs != -1 {
		t.Errorf("cycleHost from last host = %d, want -1 (All)", m.hostTabs)
	}
	m.cycleHost(-1)
	if m.hostTabs != 1 {
		t.Errorf("cycleHost(-1) = %d, want 1", m.hostTabs)
	}
}

func TestBuildItemsGroupsSessionsTogether(t *testing.T) {
	m := testModel()
	m.hostTabs = 0
	m.hosts[0].agents = []agents.Agent{
		{
			ID: "local|s1|b1", SessionID: "s1", SessionLabel: "first session",
			Project: "api-server", Context: "auth", Title: "one",
		},
		{
			ID: "local|s2|b1", SessionID: "s2", SessionLabel: "second session",
			Project: "api-server", Context: "auth", Title: "two",
		},
		{
			ID: "local|s1|b2", SessionID: "s1", SessionLabel: "first session",
			Project: "web-app", Context: "auth", Title: "three",
		},
	}

	items, total, selectedItem := m.buildItems(0)
	if total != 3 || selectedItem == -1 {
		t.Fatalf("total=%d selectedItem=%d, want 3 agents and a selected agent", total, selectedItem)
	}

	var sessions, titles []string
	for _, it := range items {
		switch it.kind {
		case kindSession:
			sessions = append(sessions, it.text)
		case kindAgent:
			titles = append(titles, it.agent.Title)
		}
	}
	if got, want := strings.Join(sessions, ","), "first session,second session"; got != want {
		t.Errorf("session order = %q, want %q", got, want)
	}
	if got, want := strings.Join(titles, ","), "one,three,two"; got != want {
		t.Errorf("agent order = %q, want %q (all s1 cards before s2)", got, want)
	}
}

func TestSelectionFollowsGroupedDisplayOrder(t *testing.T) {
	m := testModel()
	m.hostTabs = 0
	m.hosts[0].agents = []agents.Agent{
		{ID: "local|s1|b1", SessionID: "s1", Project: "api", Title: "first"},
		{ID: "local|s1|b2", SessionID: "s1", Project: "web", Title: "second"},
		{ID: "local|s2|b1", SessionID: "s2", Project: "api", Title: "third"},
	}
	m.selected = 1

	if got, ok := m.selectedAgent(); !ok || got.Title != "second" {
		t.Fatalf("selected agent = %+v, want the second card in grouped display order", got)
	}
}

func TestHostsAreSeparatedByDashedLine(t *testing.T) {
	m := testModel()
	out := stripANSI(m.View().Content)

	separators := 0
	for _, line := range strings.Split(out, "\n") {
		if strings.Trim(line, "╌") == "" && strings.Count(line, "╌") > 10 {
			separators++
		}
	}
	if separators != 1 {
		t.Errorf("host separators = %d, want 1 dashed line between laptop and build-box:\n%s", separators, out)
	}
}

func TestHeaderAlignsWithHostNameAndRightAlignsStatus(t *testing.T) {
	m := testModel().WithIcons(false)
	out := stripANSI(m.View().Content)
	lines := strings.Split(out, "\n")

	header := lines[0]
	if idx := strings.IndexFunc(header, func(r rune) bool { return r != ' ' }); idx != 1 {
		t.Errorf("Agents starts at column %d, want 1:\n%q", idx, header)
	}
	if got := ansi.StringWidth(header); got != m.width {
		t.Errorf("header width = %d, want %d with counters at the right edge:\n%q", got, m.width, header)
	}
	if !strings.HasSuffix(header, "1") {
		t.Errorf("header should end with a status counter:\n%q", header)
	}

	var host string
	for _, line := range lines[1:] {
		if strings.HasPrefix(line, " laptop") {
			host = line
			break
		}
	}
	if host == "" {
		t.Fatalf("host name line missing:\n%s", out)
	}
	if strings.Index(host, "laptop") != 1 {
		t.Errorf("host name starts at column %d, want 1:\n%q", strings.Index(host, "laptop"), host)
	}
}

func TestOfflineAndEmptyStates(t *testing.T) {
	m := testModel()
	m.width, m.height = 100, 20
	m.hosts[1].host.Status = agents.StatusOffline
	m.hosts[1].host.Error = "ssh: connect timed out"
	m.hosts[1].agents = nil
	out := stripANSI(m.View().Content)
	if !strings.Contains(out, "build-box offline") || !strings.Contains(out, "Rex couldn't reach build-box") {
		t.Errorf("offline host state missing:\n%s", out)
	}

	m = testModel()
	m.hosts[0].agents = nil
	m.hosts[1].agents = nil
	out = stripANSI(m.View().Content)
	if !strings.Contains(out, "No coding agents running") {
		t.Errorf("empty state missing:\n%s", out)
	}
}

func TestAgentTitleIsTruncatedToHalfCardWidth(t *testing.T) {
	m := testModel().WithIcons(false)
	m.width = 30
	agent := m.hosts[0].agents[0]
	agent.Title = strings.Repeat("a", 30)
	m.hosts[0].agents = []agents.Agent{agent}

	lines := m.renderItem(item{kind: kindAgent, agent: agent}, true, m.width)
	out := stripANSI(strings.Join(lines, "\n"))
	innerWidth := m.width - 5
	maxTitle := innerWidth / 2

	if strings.Contains(out, strings.Repeat("a", maxTitle+1)) {
		t.Fatalf("agent title exceeds half card width (%d):\n%s", maxTitle, out)
	}
	if !strings.Contains(out, "…") {
		t.Fatalf("agent title should be truncated with an ellipsis:\n%s", out)
	}
	if agent.IsCurrent && !strings.Contains(out, "…  here") {
		t.Fatalf("here marker should follow the truncated title:\n%s", out)
	}
}

func TestAgentCardsHaveRoundedBorders(t *testing.T) {
	m := testModel()
	out := stripANSI(m.View().Content)
	lines := strings.Split(out, "\n")
	top, bottom := 0, 0
	for _, line := range lines {
		t := strings.TrimSpace(line)
		if strings.HasPrefix(t, "╭") && strings.HasSuffix(t, "╮") {
			top++
		}
		if strings.HasPrefix(t, "╰") && strings.HasSuffix(t, "╯") {
			bottom++
		}
	}
	// Three agents, each wrapped in its own card.
	if top != 3 || bottom != 3 {
		t.Errorf("card top/bottom borders = %d/%d, want 3/3:\n%s", top, bottom, out)
	}
	// The blocked agent's note sits inside its card (card is 4 lines tall).
	if !strings.Contains(out, "│ \U000F0026 Allow git push?") {
		t.Errorf("blocked note not inside card:\n%s", out)
	}
	for _, line := range lines {
		if w := ansi.StringWidth(line); w > 100 {
			t.Errorf("card line width %d exceeds 100: %q", w, line)
		}
	}
}

func TestNoticeAndHelpFooter(t *testing.T) {
	m := testModel()
	m.notice = "Enable Remote Control in Rex Settings → General"
	m.noticeWarn = true
	out := stripANSI(m.View().Content)
	if !strings.Contains(out, m.notice) {
		t.Error("notice missing from footer")
	}
	if !strings.Contains(out, "j/k move") {
		t.Error("help line missing")
	}
}

func TestViewUsesAltScreen(t *testing.T) {
	if view := testModel().View(); !view.AltScreen {
		t.Fatal("View should enable the alternate screen")
	}
}

func TestTextInputAppendsKeyText(t *testing.T) {
	m := testModel()
	m.input = true

	next, _ := m.Update(tea.KeyPressMsg{Text: "a"})
	m = next.(Model)
	next, _ = m.Update(tea.KeyPressMsg{Text: "bc"})
	m = next.(Model)
	if m.query != "abc" {
		t.Fatalf("query = %q, want %q", m.query, "abc")
	}

	next, _ = m.Update(tea.KeyPressMsg{Code: tea.KeyBackspace})
	m = next.(Model)
	if m.query != "ab" {
		t.Fatalf("after backspace query = %q, want %q", m.query, "ab")
	}
}

func TestBackgroundColorSelectsStyles(t *testing.T) {
	m := testModel()

	lightMsg := tea.BackgroundColorMsg{Color: color.RGBA{R: 255, G: 255, B: 255, A: 255}}
	next, _ := m.Update(lightMsg)
	light := next.(Model)
	if got, want := light.styles.muted.GetForeground(), lipgloss.Color("240"); got != want {
		t.Errorf("light muted foreground = %v, want %v", got, want)
	}

	darkMsg := tea.BackgroundColorMsg{Color: color.RGBA{A: 255}}
	next, _ = m.Update(darkMsg)
	dark := next.(Model)
	if got, want := dark.styles.muted.GetForeground(), lipgloss.Color("245"); got != want {
		t.Errorf("dark muted foreground = %v, want %v", got, want)
	}
}

func TestSessionLabelsUseMutedStyle(t *testing.T) {
	m := testModel()
	raw := m.View().Content
	if !strings.Contains(raw, m.styles.muted.Render("auth session")) {
		t.Fatal("session label should use the muted gray style")
	}
}

func TestFolderIconUsesYellowStyle(t *testing.T) {
	m := testModel()
	raw := m.View().Content
	if !strings.Contains(raw, m.styles.folder.Render(m.icons.folder)) {
		t.Fatal("folder icon should use the yellow style")
	}
	if got, want := m.styles.folder.GetForeground(), lipgloss.Color("220"); got != want {
		t.Fatalf("folder icon foreground = %v, want %v", got, want)
	}
}

func TestProjectLineShowsGitBranchChangesWithColor(t *testing.T) {
	m := testModel().WithIcons(false)
	out := stripANSI(m.View().Content)
	raw := m.View().Content

	if !strings.Contains(out, "▸ api-server ⎇ main ±2") {
		t.Errorf("dirty project line missing branch changes:\n%s", out)
	}
	if !strings.Contains(out, "▸ ml-worker ⎇ release clean") {
		t.Errorf("clean project line missing branch status:\n%s", out)
	}
	if !strings.Contains(raw, m.styles.warn.Render("±2")) {
		t.Error("branch changes should use the warning color")
	}
	if !strings.Contains(raw, m.styles.done.Render("clean")) {
		t.Error("clean branch status should use the done color")
	}
	if strings.Contains(out, "api-server  ·  auth") || strings.Contains(out, "api-server · auth session") {
		t.Errorf("project line still shows session/context:\n%s", out)
	}
}

func TestHostDividerHasBlankLineBelowOnly(t *testing.T) {
	m := testModel().WithIcons(false)
	out := stripANSI(m.View().Content)
	lines := strings.Split(out, "\n")

	for i, line := range lines {
		if strings.Count(line, "╌") > 10 && strings.Trim(line, "╌") == "" {
			if i == 0 || i == len(lines)-1 || lines[i-1] == "" || lines[i+1] != "" {
				t.Fatalf("host divider at line %d should have no blank line above and one blank line below:\n%s", i, out)
			}
			return
		}
	}
	t.Fatalf("host divider missing:\n%s", out)
}

func TestHostSessionProjectAndCardsShareLeftAlignment(t *testing.T) {
	m := testModel().WithIcons(false)
	out := stripANSI(m.View().Content)
	lines := strings.Split(out, "\n")

	contains := func(sub string) string {
		for _, line := range lines {
			if strings.Contains(line, sub) {
				return line
			}
		}
		t.Fatalf("view missing line containing %q:\n%s", sub, out)
		return ""
	}

	for _, name := range []string{"laptop", "auth session", "api-server", "╭"} {
		line := contains(name)
		if idx := strings.IndexFunc(line, func(r rune) bool { return r != ' ' }); idx != 1 {
			t.Errorf("%s line starts at column %d, want 1:\n%q", name, idx, line)
		}
	}
}

func TestMouseEventsAreDisabled(t *testing.T) {
	view := testModel().View()
	if view.MouseMode != tea.MouseModeNone {
		t.Fatalf("mouse mode = %v, want MouseModeNone", view.MouseMode)
	}
	if view.OnMouse != nil {
		t.Fatal("View should not attach an OnMouse handler")
	}
}

func TestNoIconsFallbackHasNoNerdGlyphs(t *testing.T) {
	m := testModel().WithIcons(false)
	out := stripANSI(m.View().Content)

	for _, want := range []string{
		"Agents", "● 1", "✓ 1", "⠋ 1",
		"▸ api-server ⎇ main", "▸ ml-worker ⎇ release", "! Allow git push?", "✓ Done",
	} {
		if !strings.Contains(out, want) {
			t.Errorf("plain view missing %q:\n%s", want, out)
		}
	}
	for _, r := range out {
		if (r >= 0xE000 && r <= 0xF8FF) || r >= 0xF0000 {
			t.Errorf("plain view contains private-use glyph U+%04X:\n%s", r, out)
			break
		}
	}
}
