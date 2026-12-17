use crate::domain::{Agent, Host, HostStatus};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct HostRuntime {
    pub host: Host,
    pub agents: Vec<Agent>,
    pub loaded: bool,
    pub failures: usize,
    pub inflight: bool,
    pub pending: bool,
    pub cold: bool,
}

impl HostRuntime {
    pub fn new(host: Host) -> Self {
        Self {
            host,
            agents: Vec::new(),
            loaded: false,
            failures: 0,
            inflight: false,
            pending: false,
            cold: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    First,
    Last,
    EnterFilter,
    Confirm,
    Backspace,
    Clear,
    ExitFilter,
    NextHost,
    PrevHost,
    Refresh,
    Jump,
    Quit,
    Text,
}

#[derive(Debug)]
pub struct App {
    pub hosts: Vec<HostRuntime>,
    pub selected: usize,
    pub query: String,
    pub filter_mode: bool,
    pub host_tab: isize,
    pub icons: bool,
    pub notice: Option<String>,
    pub notice_warn: bool,
    pub notice_seq: u64,
    pub notice_until: Option<Instant>,
    pub spinner: usize,
    pub dirty: bool,
    pub force_repaint: bool,
    pub quit: bool,
}

impl App {
    pub fn new(hosts: Vec<HostRuntime>, icons: bool) -> Self {
        Self {
            hosts,
            selected: 0,
            query: String::new(),
            filter_mode: false,
            host_tab: -1,
            icons,
            notice: None,
            notice_warn: false,
            notice_seq: 0,
            notice_until: None,
            spinner: 0,
            dirty: true,
            force_repaint: false,
            quit: false,
        }
    }

    pub fn visible_agents(&self) -> Vec<Agent> {
        let query = self.query.trim().to_ascii_lowercase();
        self.hosts
            .iter()
            .filter(|runtime| {
                self.host_tab < 0
                    || self.host_tab as usize == self.host_index(runtime.host.id.as_str())
            })
            .flat_map(|runtime| runtime.agents.iter())
            .filter(|agent| query.is_empty() || agent.search_key.contains(query.as_str()))
            .cloned()
            .collect()
    }

    pub fn selected_agent(&self) -> Option<Agent> {
        self.visible_agents().into_iter().nth(self.selected)
    }

    pub fn handle_key(&mut self, key: Key, text: &str) {
        match (self.filter_mode, key) {
            (_, Key::Quit) => self.quit = true,
            (true, Key::ExitFilter) => {
                self.filter_mode = false;
                self.query.clear();
                self.selected = 0;
                self.dirty = true;
            }
            (true, Key::Confirm) => {
                self.filter_mode = false;
                self.dirty = true;
            }
            (true, Key::Backspace) => {
                if let Some((idx, _)) = self.query.char_indices().last() {
                    self.query.truncate(idx);
                }
                self.selected = 0;
                self.dirty = true;
            }
            (true, Key::Clear) => {
                self.query.clear();
                self.selected = 0;
                self.dirty = true;
            }
            (true, Key::Text) => {
                self.query.push_str(text);
                self.selected = 0;
                self.dirty = true;
            }
            (false, Key::Up) => {
                if self.selected > 0 {
                    self.selected -= 1;
                    self.dirty = true;
                }
            }
            (false, Key::Down) => {
                self.selected += 1;
                self.clamp_selection();
            }
            (false, Key::First) => {
                self.selected = 0;
                self.dirty = true;
            }
            (false, Key::Last) => {
                let len = self.visible_agents().len();
                self.selected = len.saturating_sub(1);
                self.dirty = true;
            }
            (false, Key::EnterFilter) => {
                self.filter_mode = true;
                self.dirty = true;
            }
            (false, Key::ExitFilter) => {
                if !self.query.is_empty() {
                    self.query.clear();
                    self.selected = 0;
                    self.dirty = true;
                }
            }
            (false, Key::NextHost) => self.cycle_host(1),
            (false, Key::PrevHost) => self.cycle_host(-1),
            (false, Key::Refresh) => self.dirty = true,
            (false, Key::Jump) => {
                self.set_notice("Jumping…", false, Some(8));
            }
            _ => {}
        }
        self.clamp_selection();
    }

    pub fn cycle_host(&mut self, direction: isize) {
        if self.hosts.is_empty() {
            self.host_tab = -1;
            return;
        }
        let max = self.hosts.len() as isize;
        if self.host_tab < 0 {
            self.host_tab = if direction > 0 { 0 } else { max - 1 };
        } else {
            self.host_tab = (self.host_tab + direction).rem_euclid(max + 1);
            if self.host_tab >= max {
                self.host_tab = -1;
            }
        }
        self.selected = 0;
        self.dirty = true;
        self.force_repaint = true;
    }

    pub fn clamp_selection(&mut self) {
        let len = self.visible_agents().len();
        if self.selected >= len {
            let new = len.saturating_sub(1);
            if new != self.selected {
                self.selected = new;
                self.dirty = true;
            }
        }
    }

    pub fn set_notice(&mut self, message: &str, warn: bool, seconds: Option<u64>) {
        self.notice_seq += 1;
        self.notice = Some(message.to_string());
        self.notice_warn = warn;
        self.notice_until =
            seconds.map(|seconds| Instant::now() + std::time::Duration::from_secs(seconds));
        self.dirty = true;
    }

    pub fn clear_notice(&mut self, seq: u64) {
        if seq == self.notice_seq {
            self.notice = None;
            self.notice_until = None;
            self.dirty = true;
        }
    }

    pub fn has_working(&self) -> bool {
        self.hosts.iter().any(|runtime| {
            runtime
                .agents
                .iter()
                .any(|agent| agent.state == crate::domain::AgentState::Working)
        })
    }

    pub fn advance_spinner(&mut self) {
        if self.has_working() {
            self.spinner = (self.spinner + 1) % 10;
            self.dirty = true;
        }
    }

    pub fn update_agents(&mut self, host_id: &str, agents: Vec<Agent>, error: Option<String>) {
        let Some(runtime) = self
            .hosts
            .iter_mut()
            .find(|runtime| runtime.host.id == host_id)
        else {
            return;
        };
        runtime.inflight = false;
        match error {
            Some(error) => {
                runtime.failures += 1;
                runtime.host.error = Some(error);
                let offline = runtime.host.local || runtime.failures >= 2;
                if offline {
                    runtime.host.status = HostStatus::Offline;
                    runtime.agents.clear();
                }
            }
            None => {
                runtime.failures = 0;
                runtime.loaded = true;
                runtime.cold = false;
                runtime.host.status = HostStatus::Online;
                runtime.host.error = None;
                runtime.agents = agents;
            }
        }
        if runtime.pending {
            runtime.pending = false;
        }
        self.clamp_selection();
        self.dirty = true;
        self.force_repaint = true;
    }

    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub fn take_force_repaint(&mut self) -> bool {
        std::mem::take(&mut self.force_repaint)
    }

    fn host_index(&self, id: &str) -> usize {
        self.hosts
            .iter()
            .position(|runtime| runtime.host.id == id)
            .unwrap_or(usize::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Agent, AgentState, SortKeys};

    fn agent() -> Agent {
        Agent {
            id: "local|s1|b1".into(),
            host_id: "local".into(),
            host_label: "laptop".into(),
            local: true,
            session_id: "s1".into(),
            session_label: "session".into(),
            window_id: "w1".into(),
            window_label: String::new(),
            block_id: "b1".into(),
            block_label: String::new(),
            project: "project".into(),
            context: String::new(),
            branch: String::new(),
            branch_changes: 0,
            agent: "codex".into(),
            title: "card".into(),
            state: AgentState::Idle,
            kind: String::new(),
            progress: None,
            msg: String::new(),
            updated_at: String::new(),
            is_current: false,
            search_key: "project codex idle laptop".into(),
            sort: SortKeys {
                state_priority: 5,
                local: true,
                session_idx: 0,
                window_idx: 0,
                block_idx: 0,
            },
        }
    }

    #[test]
    fn agent_updates_force_a_full_repaint() {
        let mut app = App::new(vec![HostRuntime::new(Host::local("laptop"))], true);
        app.update_agents("local", vec![agent()], None);
        assert!(app.take_force_repaint());
        assert!(!app.take_force_repaint());
    }
}
