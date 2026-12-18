use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum HostStatus {
    Online,
    Connecting,
    Offline,
}

impl HostStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Connecting => "connecting",
            Self::Offline => "offline",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Host {
    pub id: String,
    pub label: String,
    pub server: Option<String>,
    pub local: bool,
    pub status: HostStatus,
    pub error: Option<String>,
}

impl Host {
    pub fn local(label: impl Into<String>) -> Self {
        Self {
            id: "local".into(),
            label: label.into(),
            server: None,
            local: true,
            status: HostStatus::Online,
            error: None,
        }
    }

    pub fn remote(label: impl Into<String>) -> Self {
        let label = label.into();
        Self {
            id: label.clone(),
            label: label.clone(),
            server: Some(label),
            local: false,
            status: HostStatus::Connecting,
            error: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum AgentState {
    #[default]
    Blocked,
    Error,
    Done,
    Working,
    Idle,
    Unknown,
}

impl AgentState {
    pub fn parse(value: &str) -> Self {
        if value.eq_ignore_ascii_case("blocked") {
            Self::Blocked
        } else if value.eq_ignore_ascii_case("error") {
            Self::Error
        } else if value.eq_ignore_ascii_case("done") {
            Self::Done
        } else if value.eq_ignore_ascii_case("working") {
            Self::Working
        } else if value.eq_ignore_ascii_case("idle") {
            Self::Idle
        } else {
            Self::Unknown
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blocked => "blocked",
            Self::Error => "error",
            Self::Done => "done",
            Self::Working => "working",
            Self::Idle => "idle",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Agent {
    pub id: String,
    pub host_id: String,
    pub host_label: String,
    pub local: bool,
    pub session_id: String,
    pub session_label: String,
    pub window_id: String,
    pub window_label: String,
    pub block_id: String,
    pub block_label: String,
    pub project: String,
    pub branch: String,
    pub branch_changes: usize,
    pub agent: String,
    pub title: String,
    pub state: AgentState,
    pub kind: String,
    pub progress: Option<i32>,
    pub msg: String,
    pub updated_at: String,
    pub is_current: bool,
    pub search_key: String,
    pub sort: SortKeys,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SortKeys {
    pub state_priority: u8,
    pub local: bool,
    pub session_idx: usize,
    pub window_idx: usize,
    pub block_idx: usize,
}

pub fn state_priority(state: AgentState) -> u8 {
    match state {
        AgentState::Blocked => 1,
        AgentState::Error => 2,
        AgentState::Done => 3,
        AgentState::Working => 4,
        AgentState::Idle => 5,
        AgentState::Unknown => 6,
    }
}

pub fn sort_agents(agents: &mut [Agent]) {
    agents.sort_by(|a, b| {
        a.sort
            .state_priority
            .cmp(&b.sort.state_priority)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| b.sort.local.cmp(&a.sort.local))
            .then_with(|| a.sort.session_idx.cmp(&b.sort.session_idx))
            .then_with(|| a.sort.window_idx.cmp(&b.sort.window_idx))
            .then_with(|| a.sort.block_idx.cmp(&b.sort.block_idx))
    });
}
