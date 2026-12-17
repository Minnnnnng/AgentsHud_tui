// Package agents collects running coding agents from Rex and jumps to their panes.
package agents

const (
	StatusOnline     = "online"
	StatusConnecting = "connecting"
	StatusOffline    = "offline"
)

// Host is a local or remote Rex server being watched.
type Host struct {
	ID     string // stable key: "local" or the host label
	Label  string
	Server string // value for rex -S; empty for the local server
	Local  bool
	Status string // online | connecting | offline
	Error  string
}

// Agent is one running coding agent found in a Rex terminal block.
type Agent struct {
	ID            string
	HostID        string
	HostLabel     string
	Local         bool
	SessionID     string
	SessionLabel  string
	WindowID      string
	WindowLabel   string
	BlockID       string
	BlockLabel    string
	Project       string
	Context       string
	Branch        string
	BranchChanges int
	Agent         string
	Title         string
	State         string
	Kind          string
	Progress      *int
	Msg           string
	UpdatedAt     string
	IsCurrent     bool

	// Sort keys from Rex traversal order.
	prio             int
	sIdx, wIdx, bIdx int
}
