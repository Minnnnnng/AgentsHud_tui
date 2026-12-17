package agents

import (
	"encoding/json"
	"testing"
)

func jsonUnmarshal(b []byte, v any) error { return json.Unmarshal(b, v) }

func TestShouldRefresh(t *testing.T) {
	cases := []struct {
		line string
		want bool
	}{
		{`{"type":"block_event","payload":{"name":"title_changed"}}`, true},
		{`{"type":"client_joined"}`, false},
		{`{"type":"session_event","payload":{"event":{"type":"client_foo"}}}`, false},
		{`{"type":"session_event","payload":{"event":{"type":"block_event","payload":{"name":"title_changed"}}}}`, false},
		{`{"type":"session_event","payload":{"event":{"type":"block_event","payload":{"name":"size_changed"}}}}`, false},
		{`{"type":"session_event","payload":{"event":{"type":"block_event","payload":{"name":"bell"}}}}`, false},
		{`{"type":"session_event","payload":{"event":{"type":"block_event","payload":{"name":"process_changed"}}}}`, true},
		{`{"type":"session_event","payload":{"event":{"type":"block_event","payload":{"name":"program_status_changed"}}}}`, true},
		{`not json`, false},
		{``, false},
	}
	for _, tc := range cases {
		if got := ShouldRefresh([]byte(tc.line)); got != tc.want {
			t.Errorf("ShouldRefresh(%s) = %v, want %v", tc.line, got, tc.want)
		}
	}
}

func TestFormatStatusline(t *testing.T) {
	if got := FormatStatusline(nil); got != "no agents" {
		t.Errorf("empty = %q", got)
	}
	agents := []Agent{
		{State: "blocked"}, {State: "error"}, {State: "done"},
		{State: "working"}, {State: "idle"},
	}
	if got := FormatStatusline(agents); got != "● 2  ✓ 1  ⠋ 1" {
		t.Errorf("mixed = %q", got)
	}
	if got := FormatStatusline([]Agent{{State: "idle"}, {State: "unknown"}}); got != "2 idle" {
		t.Errorf("idle = %q", got)
	}
}
