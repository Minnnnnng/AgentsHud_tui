use crate::domain::{Agent, AgentState, Host, HostStatus};
use std::cell::Cell;
use std::collections::{hash_map::RandomState, BTreeMap};
use std::hash::{BuildHasher, Hasher};
use std::time::Instant;

pub const SEARCH_EMPTY_JOKES: [&str; 10] = [
    "grep checked the void; the void grep'd back.",
    "0 results, 1 existential exception.",
    "The cat ate the result set. Classic.",
    "404: motivation not found.",
    "Tried `rm -rf typos`; still no matches.",
    "The index is napping. Please do not disturb.",
    "NULL walked into a bar. It matched nothing.",
    "Stack overflow? No. Stack underflow.",
    "The regex works on my machine.",
    "This cat only chases bugs, not results.",
];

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
    NextBoardPage,
    PrevBoardPage,
    Left,
    Right,
    ToggleView,
    Refresh,
    Jump,
    Quit,
    Text,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchFocus {
    Input,
    Results,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ViewMode {
    List,
    Board,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoardLane {
    Working,
    Other,
    Done,
    Idle,
}

impl BoardLane {
    pub const COUNT: usize = 4;

    pub fn index(self) -> usize {
        match self {
            Self::Working => 0,
            Self::Other => 1,
            Self::Done => 2,
            Self::Idle => 3,
        }
    }

    pub fn from_index(index: usize) -> Self {
        match index % Self::COUNT {
            0 => Self::Working,
            1 => Self::Other,
            2 => Self::Done,
            _ => Self::Idle,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Working => "WORKING",
            Self::Other => "OTHER",
            Self::Done => "DONE",
            Self::Idle => "IDLE",
        }
    }

    pub fn contains(self, state: AgentState) -> bool {
        match self {
            Self::Working => matches!(state, AgentState::Working | AgentState::Blocked),
            Self::Other => matches!(state, AgentState::Error | AgentState::Unknown),
            Self::Done => state == AgentState::Done,
            Self::Idle => state == AgentState::Idle,
        }
    }
}

#[derive(Debug)]
pub struct App {
    pub hosts: Vec<HostRuntime>,
    pub selected: usize,
    pub query: String,
    pub search_focus: Option<SearchFocus>,
    pub host_tab: isize,
    pub view_mode: ViewMode,
    pub board_lane: BoardLane,
    pub list_scroll: Cell<usize>,
    pub board_scrolls: Cell<[usize; BoardLane::COUNT]>,
    pub icons: bool,
    pub agent_icons: BTreeMap<String, Option<String>>,
    pub notice: Option<String>,
    pub notice_warn: bool,
    pub notice_seq: u64,
    pub notice_until: Option<Instant>,
    pub spinner: usize,
    pub search_empty_frame: usize,
    pub search_empty_joke: usize,
    pub dirty: bool,
    pub force_repaint: bool,
    pub quit: bool,
}

impl App {
    pub fn new(hosts: Vec<HostRuntime>, icons: bool) -> Self {
        Self::with_settings(hosts, icons, BTreeMap::new(), ViewMode::List)
    }

    pub fn with_settings(
        hosts: Vec<HostRuntime>,
        icons: bool,
        agent_icons: BTreeMap<String, Option<String>>,
        view_mode: ViewMode,
    ) -> Self {
        Self {
            hosts,
            selected: 0,
            query: String::new(),
            search_focus: None,
            host_tab: -1,
            view_mode,
            board_lane: BoardLane::Working,
            list_scroll: Cell::new(0),
            board_scrolls: Cell::new([0; BoardLane::COUNT]),
            icons,
            agent_icons,
            notice: None,
            notice_warn: false,
            notice_seq: 0,
            notice_until: None,
            spinner: 0,
            search_empty_frame: 0,
            search_empty_joke: random_search_empty_joke(),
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

    pub fn active_agents(&self) -> Vec<Agent> {
        match self.view_mode {
            ViewMode::List => self.visible_agents(),
            ViewMode::Board => self.board_lane_agents(),
        }
    }

    pub fn board_lane_agents(&self) -> Vec<Agent> {
        let query = self.query.trim().to_ascii_lowercase();
        let mut groups: Vec<(String, Vec<Agent>)> = Vec::new();
        for agent in self
            .hosts
            .iter()
            .filter(|runtime| {
                self.host_tab < 0
                    || self.host_tab as usize == self.host_index(runtime.host.id.as_str())
            })
            .flat_map(|runtime| runtime.agents.iter())
            .filter(|agent| self.board_lane.contains(agent.state))
            .filter(|agent| query.is_empty() || agent.search_key.contains(query.as_str()))
        {
            let project = if agent.project.is_empty() {
                "unknown".to_string()
            } else {
                agent.project.clone()
            };
            if let Some(group) = groups.iter_mut().find(|(name, _)| *name == project) {
                group.1.push(agent.clone());
            } else {
                groups.push((project, vec![agent.clone()]));
            }
        }
        groups.into_iter().flat_map(|(_, agents)| agents).collect()
    }

    pub fn selected_agent(&self) -> Option<Agent> {
        self.active_agents().into_iter().nth(self.selected)
    }

    pub fn reset_scroll(&self) {
        self.list_scroll.set(0);
        self.board_scrolls.set([0; BoardLane::COUNT]);
    }

    pub fn reset_board_lane_scroll(&self, lane: BoardLane) {
        let mut scrolls = self.board_scrolls.get();
        scrolls[lane.index()] = 0;
        self.board_scrolls.set(scrolls);
    }

    pub fn toggle_view_mode(&mut self) {
        self.view_mode = match self.view_mode {
            ViewMode::List => ViewMode::Board,
            ViewMode::Board => ViewMode::List,
        };
        self.selected = 0;
        self.reset_scroll();
        self.dirty = true;
    }

    pub fn cycle_board_lane(&mut self, direction: isize) {
        let current = self.board_lane.index() as isize;
        self.board_lane = BoardLane::from_index(
            (current + direction).rem_euclid(BoardLane::COUNT as isize) as usize,
        );
        self.selected = 0;
        self.reset_board_lane_scroll(self.board_lane);
        self.dirty = true;
    }

    pub fn search_input_focused(&self) -> bool {
        self.search_focus == Some(SearchFocus::Input)
    }

    pub fn search_results_focused(&self) -> bool {
        self.search_focus == Some(SearchFocus::Results)
    }

    pub fn search_active(&self) -> bool {
        self.search_focus.is_some()
    }

    pub fn should_jump_on_confirm(&self) -> bool {
        !self.search_input_focused()
    }

    pub fn search_has_no_results(&self) -> bool {
        if self.search_focus.is_none() || self.query.trim().is_empty() {
            return false;
        }
        self.hosts.iter().any(|runtime| {
            runtime.loaded
                && runtime.host.status == HostStatus::Online
                && (self.host_tab < 0
                    || self.host_tab as usize == self.host_index(runtime.host.id.as_str()))
        }) && !self.has_matching_agents()
    }

    fn has_matching_agents(&self) -> bool {
        let query = self.query.trim().to_ascii_lowercase();
        self.hosts
            .iter()
            .filter(|runtime| {
                self.host_tab < 0
                    || self.host_tab as usize == self.host_index(runtime.host.id.as_str())
            })
            .flat_map(|runtime| runtime.agents.iter())
            .any(|agent| query.is_empty() || agent.search_key.contains(query.as_str()))
    }

    pub fn advance_search_empty_animation(&mut self) {
        self.search_empty_frame = (self.search_empty_frame + 1) % 2;
        self.dirty = true;
    }

    pub fn shuffle_search_empty_joke(&mut self) {
        self.search_empty_joke = random_search_empty_joke();
        self.dirty = true;
    }

    pub fn search_empty_joke_line(&self) -> &'static str {
        SEARCH_EMPTY_JOKES
            .get(self.search_empty_joke)
            .copied()
            .unwrap_or(SEARCH_EMPTY_JOKES[0])
    }

    pub fn reset_search_empty_animation(&mut self) {
        if self.search_empty_frame != 0 {
            self.search_empty_frame = 0;
            self.dirty = true;
        }
    }

    pub fn handle_key(&mut self, key: Key, text: &str) {
        if key == Key::ToggleView {
            self.toggle_view_mode();
            return;
        }

        match (self.search_focus, key) {
            (_, Key::Quit) => self.quit = true,
            (Some(SearchFocus::Input), Key::ExitFilter) => self.exit_search(),
            (Some(SearchFocus::Input), Key::Confirm) => self.commit_search(),
            (Some(SearchFocus::Input), Key::Backspace) => {
                if let Some((idx, _)) = self.query.char_indices().last() {
                    self.query.truncate(idx);
                    self.selected = 0;
                    self.reset_scroll();
                    self.dirty = true;
                }
            }
            (Some(SearchFocus::Input), Key::Clear) => {
                if !self.query.is_empty() {
                    self.query.clear();
                    self.selected = 0;
                    self.reset_scroll();
                    self.dirty = true;
                }
            }
            (Some(SearchFocus::Input), Key::NextBoardPage) => {
                if self.view_mode == ViewMode::Board {
                    self.cycle_board_lane(1);
                } else {
                    self.cycle_host(1);
                }
            }
            (Some(SearchFocus::Input), Key::PrevBoardPage) => {
                if self.view_mode == ViewMode::Board {
                    self.cycle_board_lane(-1);
                } else {
                    self.cycle_host(-1);
                }
            }
            (Some(SearchFocus::Input), Key::NextHost) => self.cycle_host(1),
            (Some(SearchFocus::Input), Key::PrevHost) => self.cycle_host(-1),
            (Some(SearchFocus::Input), Key::Text) => {
                if !text.is_empty() {
                    self.query.push_str(text);
                    self.selected = 0;
                    self.reset_scroll();
                    self.dirty = true;
                }
            }
            (Some(SearchFocus::Results), Key::ExitFilter) => self.exit_search(),
            (Some(SearchFocus::Results), Key::EnterFilter) => {
                self.search_focus = Some(SearchFocus::Input);
                self.dirty = true;
            }
            (Some(SearchFocus::Results), Key::Up) => {
                if self.selected > 0 {
                    self.selected -= 1;
                    self.dirty = true;
                }
            }
            (Some(SearchFocus::Results), Key::Down) => {
                let max = self.active_agents().len().saturating_sub(1);
                if self.selected < max {
                    self.selected += 1;
                    self.dirty = true;
                }
            }
            (Some(SearchFocus::Results), Key::First) => {
                if self.selected != 0 {
                    self.selected = 0;
                    self.dirty = true;
                }
            }
            (Some(SearchFocus::Results), Key::Last) => {
                let last = self.active_agents().len().saturating_sub(1);
                if self.selected != last {
                    self.selected = last;
                    self.dirty = true;
                }
            }
            (Some(SearchFocus::Results), Key::NextBoardPage) => {
                if self.view_mode == ViewMode::Board {
                    self.cycle_board_lane(1);
                } else {
                    self.cycle_host(1);
                }
            }
            (Some(SearchFocus::Results), Key::PrevBoardPage) => {
                if self.view_mode == ViewMode::Board {
                    self.cycle_board_lane(-1);
                } else {
                    self.cycle_host(-1);
                }
            }
            (Some(SearchFocus::Results), Key::NextHost) => self.cycle_host(1),
            (Some(SearchFocus::Results), Key::PrevHost) => self.cycle_host(-1),
            (Some(SearchFocus::Results), Key::Refresh) => {
                self.dirty = true;
                self.force_repaint = true;
            }
            (None, Key::Up) => {
                if self.selected > 0 {
                    self.selected -= 1;
                    self.dirty = true;
                }
            }
            (None, Key::Down) => {
                let max = self.active_agents().len().saturating_sub(1);
                if self.selected < max {
                    self.selected += 1;
                    self.dirty = true;
                }
            }
            (None, Key::First) => {
                if self.selected != 0 {
                    self.selected = 0;
                    self.dirty = true;
                }
            }
            (None, Key::Last) => {
                let last = self.active_agents().len().saturating_sub(1);
                if self.selected != last {
                    self.selected = last;
                    self.dirty = true;
                }
            }
            (None, Key::EnterFilter) => {
                self.search_focus = Some(SearchFocus::Input);
                self.dirty = true;
            }
            (None, Key::ExitFilter) => {
                if !self.query.is_empty() {
                    self.query.clear();
                    self.selected = 0;
                    self.reset_scroll();
                    self.dirty = true;
                }
            }
            (None, Key::NextBoardPage) => {
                if self.view_mode == ViewMode::Board {
                    self.cycle_board_lane(1);
                } else {
                    self.cycle_host(1);
                }
            }
            (None, Key::PrevBoardPage) => {
                if self.view_mode == ViewMode::Board {
                    self.cycle_board_lane(-1);
                } else {
                    self.cycle_host(-1);
                }
            }
            (None, Key::Left) => {
                if self.view_mode == ViewMode::Board {
                    self.cycle_board_lane(-1);
                }
            }
            (None, Key::Right) => {
                if self.view_mode == ViewMode::Board {
                    self.cycle_board_lane(1);
                }
            }
            (None, Key::NextHost) => self.cycle_host(1),
            (None, Key::PrevHost) => self.cycle_host(-1),
            (None, Key::Refresh) => {
                self.dirty = true;
                self.force_repaint = true;
            }
            (None, Key::Jump) => {
                self.set_notice("Jumping…", false, Some(8));
            }
            _ => {}
        }
        self.clamp_selection();
    }

    fn commit_search(&mut self) {
        if self.query.trim().is_empty() {
            self.exit_search();
            return;
        }
        if self.active_agents().is_empty() {
            self.selected = 0;
            return;
        }
        self.search_focus = Some(SearchFocus::Results);
        self.selected = 0;
        self.reset_scroll();
        self.dirty = true;
    }

    fn exit_search(&mut self) {
        self.search_focus = None;
        self.query.clear();
        self.selected = 0;
        self.reset_scroll();
        self.dirty = true;
    }

    pub fn cycle_host(&mut self, direction: isize) {
        if self.hosts.is_empty() {
            self.host_tab = -1;
            return;
        }
        let prev_tab = self.host_tab;
        let prev_selected = self.selected;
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
        self.reset_scroll();
        if self.host_tab != prev_tab || self.selected != prev_selected {
            self.dirty = true;
        }
        if self.search_results_focused() && self.search_has_no_results() {
            self.search_focus = Some(SearchFocus::Input);
            self.dirty = true;
        }
    }

    pub fn clamp_selection(&mut self) {
        let len = self.active_agents().len();
        if self.selected >= len {
            let new = len.saturating_sub(1);
            if new != self.selected {
                self.selected = new;
                self.dirty = true;
            }
        }
    }

    fn reconcile_selection(&mut self, preferred_id: Option<&str>) {
        let len = self.active_agents().len();
        if len == 0 {
            self.selected = 0;
            if self.search_results_focused() && !self.query.trim().is_empty() {
                self.search_focus = Some(SearchFocus::Input);
                self.dirty = true;
            }
            return;
        }

        if let Some(id) = preferred_id {
            if let Some(index) = self.active_agents().iter().position(|agent| agent.id == id) {
                if self.selected != index {
                    self.selected = index;
                    self.dirty = true;
                }
                return;
            }
        }

        if self.selected >= len {
            self.selected = 0;
            self.dirty = true;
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
        let preferred_id = self.selected_agent().map(|agent| agent.id);
        let Some(runtime) = self
            .hosts
            .iter_mut()
            .find(|runtime| runtime.host.id == host_id)
        else {
            return;
        };
        let newly_blocked_id = if error.is_none() {
            agents
                .iter()
                .find(|agent| {
                    agent.state == AgentState::Blocked
                        && !runtime
                            .agents
                            .iter()
                            .any(|old| old.id == agent.id && old.state == AgentState::Blocked)
                })
                .map(|agent| agent.id.clone())
        } else {
            None
        };
        runtime.inflight = false;
        let mut changed = false;
        match error {
            Some(error) => {
                runtime.failures += 1;
                if runtime.host.error.as_deref() != Some(error.as_str()) {
                    runtime.host.error = Some(error);
                    changed = true;
                }
                let offline = runtime.host.local || runtime.failures >= 2;
                if offline {
                    if runtime.host.status != HostStatus::Offline {
                        runtime.host.status = HostStatus::Offline;
                        changed = true;
                    }
                    if !runtime.agents.is_empty() {
                        runtime.agents.clear();
                        changed = true;
                    }
                }
            }
            None => {
                runtime.failures = 0;
                if !runtime.loaded {
                    runtime.loaded = true;
                    changed = true;
                }
                runtime.cold = false;
                if runtime.host.status != HostStatus::Online {
                    runtime.host.status = HostStatus::Online;
                    changed = true;
                }
                if runtime.host.error.take().is_some() {
                    changed = true;
                }
                if runtime.agents != agents {
                    runtime.agents = agents;
                    changed = true;
                }
            }
        }
        if runtime.pending {
            runtime.pending = false;
        }
        let preferred_id = newly_blocked_id.or(preferred_id);
        self.reconcile_selection(preferred_id.as_deref());
        if changed {
            self.dirty = true;
        }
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

fn random_search_empty_joke() -> usize {
    (RandomState::new().build_hasher().finish() as usize) % SEARCH_EMPTY_JOKES.len()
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

    fn agent_with_id(id: &str) -> Agent {
        let mut result = agent();
        result.id = id.into();
        result.search_key = format!("project {}", id);
        result
    }

    fn agent_with_state(id: &str, state: AgentState) -> Agent {
        let mut result = agent_with_id(id);
        result.state = state;
        result
    }

    #[test]
    fn agent_updates_only_mark_dirty_on_change_without_force_repaint() {
        let mut app = App::new(vec![HostRuntime::new(Host::local("laptop"))], true);
        assert!(app.take_dirty());

        app.update_agents("local", vec![agent()], None);
        assert!(app.take_dirty());
        assert!(!app.take_force_repaint());

        app.update_agents("local", vec![agent()], None);
        assert!(!app.take_dirty());
        assert!(!app.take_force_repaint());

        let mut updated = agent();
        updated.title = "updated card".into();
        app.update_agents("local", vec![updated], None);
        assert!(app.take_dirty());
        assert!(!app.take_force_repaint());
    }

    #[test]
    fn newly_blocked_agent_is_selected_for_quick_jump() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![agent_with_state("idle", AgentState::Idle)];
        let mut app = App::new(vec![runtime], true);
        let _ = app.take_dirty();

        let blocked = agent_with_state("blocked", AgentState::Blocked);
        let idle = agent_with_state("idle", AgentState::Idle);
        app.update_agents("local", vec![blocked, idle], None);

        assert_eq!(
            app.selected_agent().map(|agent| agent.id),
            Some("blocked".into())
        );
    }

    #[test]
    fn an_existing_blocked_agent_does_not_steal_selection_back() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![
            agent_with_state("blocked", AgentState::Blocked),
            agent_with_state("idle", AgentState::Idle),
        ];
        let mut app = App::new(vec![runtime], true);
        let _ = app.take_dirty();

        app.handle_key(Key::Down, "");
        assert_eq!(
            app.selected_agent().map(|agent| agent.id),
            Some("idle".into())
        );

        app.update_agents(
            "local",
            vec![
                agent_with_state("blocked", AgentState::Blocked),
                agent_with_state("idle", AgentState::Idle),
            ],
            None,
        );

        assert_eq!(
            app.selected_agent().map(|agent| agent.id),
            Some("idle".into())
        );
    }

    #[test]
    fn agent_transitioning_to_blocked_is_selected() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![agent_with_state("same", AgentState::Idle)];
        let mut app = App::new(vec![runtime], true);
        let _ = app.take_dirty();

        app.update_agents(
            "local",
            vec![agent_with_state("same", AgentState::Blocked)],
            None,
        );

        assert_eq!(
            app.selected_agent().map(|agent| agent.id),
            Some("same".into())
        );
        assert_eq!(
            app.selected_agent().map(|agent| agent.state),
            Some(AgentState::Blocked)
        );
    }

    #[test]
    fn manual_refresh_sets_force_repaint_and_noop_update_preserves_it() {
        let mut app = App::new(vec![HostRuntime::new(Host::local("laptop"))], true);
        app.update_agents("local", vec![agent()], None);
        let _ = app.take_dirty();
        let _ = app.take_force_repaint();

        app.handle_key(Key::Refresh, "");
        app.update_agents("local", vec![agent()], None);

        assert!(app.take_dirty());
        assert!(app.take_force_repaint());
    }

    #[test]
    fn cycle_host_uses_incremental_repaint() {
        let mut app = App::new(
            vec![
                HostRuntime::new(Host::local("laptop")),
                HostRuntime::new(Host::remote("mini")),
            ],
            true,
        );
        let _ = app.take_dirty();

        app.cycle_host(1);
        assert!(app.take_dirty());
        assert!(!app.take_force_repaint());
    }

    #[test]
    fn boundary_navigation_does_not_mark_dirty() {
        let mut app = App::new(vec![HostRuntime::new(Host::local("laptop"))], true);
        let _ = app.take_dirty();

        app.handle_key(Key::Up, "");
        app.handle_key(Key::First, "");
        app.handle_key(Key::Down, "");
        app.handle_key(Key::Last, "");
        assert!(!app.take_dirty());

        app.update_agents("local", vec![agent()], None);
        let _ = app.take_dirty();

        app.handle_key(Key::Up, "");
        app.handle_key(Key::First, "");
        app.handle_key(Key::Down, "");
        app.handle_key(Key::Last, "");
        assert!(!app.take_dirty());
    }
    #[test]
    fn committed_search_moves_focus_to_results_and_selects_the_first_match() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![agent_with_id("first"), agent_with_id("second")];
        let mut app = App::new(vec![runtime], true);
        let _ = app.take_dirty();

        app.handle_key(Key::EnterFilter, "");
        app.handle_key(Key::Text, "project");
        app.handle_key(Key::Confirm, "");

        assert_eq!(app.search_focus, Some(SearchFocus::Results));
        assert_eq!(app.query, "project");
        assert_eq!(app.selected, 0);
        assert_eq!(
            app.selected_agent().map(|agent| agent.id),
            Some("first".into())
        );
    }

    #[test]
    fn confirm_jumps_outside_search_input_mode() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![agent()];
        let mut app = App::new(vec![runtime], true);
        let _ = app.take_dirty();

        assert!(app.should_jump_on_confirm());

        app.search_focus = Some(SearchFocus::Input);
        assert!(!app.should_jump_on_confirm());

        app.search_focus = Some(SearchFocus::Results);
        assert!(app.should_jump_on_confirm());
    }

    #[test]
    fn empty_search_keeps_input_focus() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.loaded = true;
        runtime.agents = vec![agent()];
        let mut app = App::new(vec![runtime], true);
        let _ = app.take_dirty();

        app.handle_key(Key::EnterFilter, "");
        app.handle_key(Key::Text, "missing");
        app.handle_key(Key::Confirm, "");

        assert_eq!(app.search_focus, Some(SearchFocus::Input));
        assert!(app.search_has_no_results());
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn whitespace_only_search_exits_search_mode() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![agent()];
        let mut app = App::new(vec![runtime], true);
        let _ = app.take_dirty();

        app.handle_key(Key::EnterFilter, "");
        app.handle_key(Key::Text, "   ");
        app.handle_key(Key::Confirm, "");

        assert_eq!(app.search_focus, None);
        assert!(app.query.is_empty());
    }

    #[test]
    fn slash_refocuses_the_search_box_from_results() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![agent()];
        let mut app = App::new(vec![runtime], true);
        app.handle_key(Key::EnterFilter, "");
        app.handle_key(Key::Text, "project");
        app.handle_key(Key::Confirm, "");
        let _ = app.take_dirty();

        app.handle_key(Key::EnterFilter, "");

        assert_eq!(app.search_focus, Some(SearchFocus::Input));
        assert!(app.take_dirty());
    }

    #[test]
    fn search_results_become_empty_after_refresh_and_return_focus_to_input() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![agent()];
        let mut app = App::new(vec![runtime], true);
        app.handle_key(Key::EnterFilter, "");
        app.handle_key(Key::Text, "project");
        app.handle_key(Key::Confirm, "");
        let _ = app.take_dirty();

        app.update_agents("local", Vec::new(), None);

        assert_eq!(app.search_focus, Some(SearchFocus::Input));
        assert!(app.search_has_no_results());
        assert!(app.take_dirty());
    }

    #[test]
    fn tab_switches_host_while_search_input_is_focused() {
        let mut first = HostRuntime::new(Host::local("laptop"));
        first.loaded = true;
        first.agents = vec![agent()];
        let mut second = HostRuntime::new(Host::remote("mini"));
        second.host.status = HostStatus::Online;
        second.loaded = true;
        let mut app = App::new(vec![first, second], true);
        app.query = "project".into();
        app.search_focus = Some(SearchFocus::Input);

        app.handle_key(Key::NextHost, "");

        assert_eq!(app.host_tab, 0);
        assert_eq!(app.search_focus, Some(SearchFocus::Input));
        assert_eq!(app.query, "project");
    }

    #[test]
    fn switching_to_an_empty_host_returns_search_focus_to_input() {
        let mut local = HostRuntime::new(Host::local("laptop"));
        local.loaded = true;
        local.agents = vec![agent()];
        let mut remote = HostRuntime::new(Host::remote("mini"));
        remote.host.status = HostStatus::Online;
        remote.loaded = true;
        let mut app = App::new(vec![local, remote], true);
        app.query = "project".into();
        app.search_focus = Some(SearchFocus::Results);

        app.cycle_host(1);
        app.cycle_host(1);

        assert_eq!(app.search_focus, Some(SearchFocus::Input));
        assert!(app.search_has_no_results());
    }

    #[test]
    fn search_empty_animation_advances_and_resets() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.loaded = true;
        runtime.agents = vec![agent()];
        let mut app = App::new(vec![runtime], true);
        let _ = app.take_dirty();

        app.handle_key(Key::EnterFilter, "");
        app.handle_key(Key::Text, "missing");
        app.advance_search_empty_animation();
        assert_eq!(app.search_empty_frame, 1);
        assert!(app.take_dirty());
        app.advance_search_empty_animation();
        assert_eq!(app.search_empty_frame, 0);

        app.handle_key(Key::ExitFilter, "");
        app.reset_search_empty_animation();
        assert_eq!(app.search_empty_frame, 0);
    }

    #[test]
    fn refresh_preserves_selected_agent_id_when_order_changes() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        let first = agent_with_id("first");
        let second = agent_with_id("second");
        runtime.agents = vec![first.clone(), second.clone()];
        let mut app = App::new(vec![runtime], true);
        app.update_agents("local", vec![first, second], None);
        let _ = app.take_dirty();

        app.handle_key(Key::Down, "");
        assert_eq!(
            app.selected_agent().map(|agent| agent.id),
            Some("second".into())
        );

        app.update_agents(
            "local",
            vec![agent_with_id("second"), agent_with_id("first")],
            None,
        );

        assert_eq!(
            app.selected_agent().map(|agent| agent.id),
            Some("second".into())
        );
    }

    #[test]
    fn board_mode_uses_tab_for_lanes_and_brackets_for_hosts() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.loaded = true;
        runtime.agents = vec![agent_with_state("working", AgentState::Working)];
        let mut app = App::new(vec![runtime], true);
        let _ = app.take_dirty();

        app.handle_key(Key::ToggleView, "");
        assert_eq!(app.view_mode, ViewMode::Board);
        assert_eq!(app.board_lane, BoardLane::Working);

        app.handle_key(Key::NextBoardPage, "");
        assert_eq!(app.board_lane, BoardLane::Other);
        app.handle_key(Key::PrevBoardPage, "");
        assert_eq!(app.board_lane, BoardLane::Working);
        app.handle_key(Key::Right, "");
        assert_eq!(app.board_lane, BoardLane::Other);
        app.handle_key(Key::Left, "");
        assert_eq!(app.board_lane, BoardLane::Working);

        app.handle_key(Key::NextHost, "");
        assert_eq!(app.host_tab, 0);
        assert!(app.take_dirty());
    }

    #[test]
    fn board_working_lane_contains_blocked_and_working_agents() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.loaded = true;
        runtime.agents = vec![
            agent_with_state("blocked", AgentState::Blocked),
            agent_with_state("working", AgentState::Working),
            agent_with_state("idle", AgentState::Idle),
        ];
        let mut app = App::new(vec![runtime], true);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let ids = app
            .board_lane_agents()
            .into_iter()
            .map(|agent| agent.id)
            .collect::<Vec<_>>();

        assert_eq!(ids, vec!["blocked".to_string(), "working".to_string()]);
    }

    #[test]
    fn board_other_lane_contains_error_and_unknown_agents() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.loaded = true;
        runtime.agents = vec![
            agent_with_state("error", AgentState::Error),
            agent_with_state("unknown", AgentState::Unknown),
            agent_with_state("working", AgentState::Working),
        ];
        let mut app = App::new(vec![runtime], true);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Other;

        let ids = app
            .board_lane_agents()
            .into_iter()
            .map(|agent| agent.id)
            .collect::<Vec<_>>();

        assert_eq!(ids, vec!["error".to_string(), "unknown".to_string()]);
    }

    #[test]
    fn board_selection_moves_within_the_current_lane() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.loaded = true;
        runtime.agents = vec![
            agent_with_state("blocked", AgentState::Blocked),
            agent_with_state("working", AgentState::Working),
        ];
        let mut app = App::new(vec![runtime], true);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        assert_eq!(
            app.selected_agent().map(|agent| agent.id),
            Some("blocked".into())
        );
        app.handle_key(Key::Down, "");
        assert_eq!(
            app.selected_agent().map(|agent| agent.id),
            Some("working".into())
        );
        app.handle_key(Key::Up, "");
        assert_eq!(
            app.selected_agent().map(|agent| agent.id),
            Some("blocked".into())
        );
    }
}
