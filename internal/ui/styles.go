package ui

import "charm.land/lipgloss/v2"

type styles struct {
	title              lipgloss.Style
	muted              lipgloss.Style
	accent             lipgloss.Style
	blocked            lipgloss.Style
	blockedPill        lipgloss.Style
	blockedPillCap     lipgloss.Style
	err                lipgloss.Style
	warn               lipgloss.Style
	done               lipgloss.Style
	working            lipgloss.Style
	host               lipgloss.Style
	folder             lipgloss.Style
	project            lipgloss.Style
	agentTitle         lipgloss.Style
	here               lipgloss.Style
	note               lipgloss.Style
	tab                lipgloss.Style
	tabActive          lipgloss.Style
	cardBorder         lipgloss.Style
	cardBorderSelected lipgloss.Style
	cardBorderBlocked  lipgloss.Style
	cardBorderError    lipgloss.Style
}

func newStyles(isDark bool) styles {
	lightDark := lipgloss.LightDark(isDark)

	return styles{
		title: lipgloss.NewStyle().Bold(true),
		muted: lipgloss.NewStyle().Foreground(lightDark(lipgloss.Color("240"), lipgloss.Color("245"))),
		accent: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("25"), lipgloss.Color("39"))).
			Bold(true),
		blocked: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("166"), lipgloss.Color("214"))).
			Bold(true),
		blockedPill: lipgloss.NewStyle().
			Background(lightDark(lipgloss.Color("166"), lipgloss.Color("214"))).
			Foreground(lightDark(lipgloss.Color("231"), lipgloss.Color("16"))).
			Bold(true).
			Padding(0, 1),
		blockedPillCap: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("166"), lipgloss.Color("214"))),
		err: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("160"), lipgloss.Color("203"))).
			Bold(true),
		warn: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("166"), lipgloss.Color("214"))),
		done: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("28"), lipgloss.Color("42"))),
		working: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("30"), lipgloss.Color("39"))),
		host: lipgloss.NewStyle().
			Bold(true).
			Foreground(lightDark(lipgloss.Color("25"), lipgloss.Color("111"))),
		folder: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("136"), lipgloss.Color("220"))),
		project:    lipgloss.NewStyle().Bold(true),
		agentTitle: lipgloss.NewStyle().Bold(true),
		here: lipgloss.NewStyle().
			Bold(true).
			Foreground(lightDark(lipgloss.Color("28"), lipgloss.Color("42"))),
		note: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("166"), lipgloss.Color("214"))),
		tab: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("245"), lipgloss.Color("245"))),
		tabActive: lipgloss.NewStyle().
			Reverse(true).
			Bold(true),
		cardBorder: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("248"), lipgloss.Color("240"))),
		cardBorderSelected: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("25"), lipgloss.Color("39"))).
			Bold(true),
		cardBorderBlocked: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("166"), lipgloss.Color("214"))),
		cardBorderError: lipgloss.NewStyle().
			Foreground(lightDark(lipgloss.Color("160"), lipgloss.Color("203"))),
	}
}

var spinnerFrames = []string{"⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"}
