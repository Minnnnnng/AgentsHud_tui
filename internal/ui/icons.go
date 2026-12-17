package ui

import "github.com/minnnnnng/rex-agents-tui/internal/agents"

// iconSet holds the glyphs the view draws that depend on Nerd Font support.
// Strings use escaped codepoints so the exact glyph is easy to verify.
type iconSet struct {
	nerd bool

	robot, laptop, server, serverOff, sync, list string
	folder, mapMarker, branch                    string
	pillLeft, pillRight                          string
	magnify, refresh, keyboard                   string
	lock, closeCircle, checkCircle               string
	clock, helpCircle, attention, alert, info    string

	agents map[string]string
}

// nerdIcons uses Nerd Fonts v3 Material Design / Font Awesome style glyphs.
var nerdIcons = iconSet{
	nerd:        true,
	robot:       "\U000F06A9", // md-robot
	laptop:      "\U000F0322", // md-laptop
	server:      "\U000F048B", // md-server
	serverOff:   "\U000F048E", // md-server_network_off
	sync:        "\U000F04E6", // md-sync
	list:        "\U000F0572", // md-view_list
	folder:      "\U000F024B", // md-folder
	branch:      "\U000F062C", // md-source_branch
	mapMarker:   "\U000F034E", // md-map_marker
	pillLeft:    "\uE0B6",     // powerline rounded left half circle
	pillRight:   "\uE0B4",     // powerline rounded right half circle
	magnify:     "\U000F0349", // md-magnify
	refresh:     "\U000F0450", // md-refresh
	keyboard:    "\U000F030C", // md-keyboard
	lock:        "\U000F033E", // md-lock
	closeCircle: "\U000F0159", // md-close_circle
	checkCircle: "\U000F05E0", // md-check_circle
	clock:       "\U000F0954", // md-clock
	helpCircle:  "\U000F02D7", // md-help_circle
	attention:   "\U000F0026", // md-alert
	alert:       "\U000F0026", // md-alert
	info:        "\U000F02FC", // md-information
	agents: map[string]string{
		"pi":       "\U000F03FF", // md-pi
		"claude":   "\U000F0AE2", // md-star_four_points
		"codex":    "\U000F0169", // md-code_braces
		"agy":      "\U000F0674", // md-creation
		"gemini":   "\U000F1545", // md-shimmer
		"opencode": "\U000F018D", // md-console
		"amp":      "\U000F0DB3", // md-bolt
		"aider":    "\U000F03EB", // md-pencil
		"crush":    "\U000F01A6", // md-cube
	},
}

// plainIcons reproduces the pre-icon glyphs for --no-icons.
var plainIcons = iconSet{
	folder:      "▸",
	branch:      "⎇",
	magnify:     "/",
	lock:        "●",
	closeCircle: "✗",
	checkCircle: "✓",
	attention:   "●",
	alert:       "!",
}

func (ic iconSet) agent(name string) string {
	if icon, ok := ic.agents[name]; ok {
		return icon
	}
	return ic.robot
}

func (ic iconSet) host(local bool, status string) string {
	switch status {
	case agents.StatusOffline:
		return ic.serverOff
	case agents.StatusConnecting:
		return ic.sync
	}
	if local {
		return ic.laptop
	}
	return ic.server
}

func withIcon(icon, text string) string {
	if icon == "" {
		return text
	}
	return icon + " " + text
}
