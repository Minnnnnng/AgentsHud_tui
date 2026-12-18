use crate::collect::{
    BlockData, CollectOutput, ProcessEntry, ProcessInfo, StatusInfo, StatusRecord,
};
use crate::domain::{sort_agents, state_priority, Agent, AgentState, Host, SortKeys};
use crate::metadata::{AgyCache, GitCache};
use crate::settings::{basename, default_agent_whitelist, proc_token};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct ResolvedStatus<'a> {
    state: AgentState,
    kind: &'a str,
    progress: Option<i32>,
    app: &'a str,
    title: &'a str,
    msg: &'a str,
    updated_at: &'a str,
    priority: u8,
}

pub fn resolve_agents(
    data: &CollectOutput,
    host: &Host,
    whitelist: Option<&BTreeMap<String, String>>,
    git: &mut GitCache,
    agy: &mut AgyCache,
) -> Vec<Agent> {
    let defaults;
    let whitelist = match whitelist {
        Some(list) => list,
        None => {
            defaults = default_agent_whitelist();
            &defaults
        }
    };
    let mut entries = Vec::new();
    for (s_idx, session) in data.sessions.as_slice().iter().enumerate() {
        let session_label = first_non_empty(&session.label, &session.session_id);
        for (w_idx, window) in session.windows.as_slice().iter().enumerate() {
            let window_context =
                if !window.label.is_empty() && !is_default_window_label(&window.label) {
                    window.label.as_str()
                } else if session_label != host.label {
                    session_label
                } else {
                    ""
                };
            let active_window =
                session.active_window_id.is_empty() || session.active_window_id == window.window_id;
            for (b_idx, block) in window.blocks.as_slice().iter().enumerate() {
                let status = pick_best_status(block.program_status.as_ref());
                let (mut agent_name, mut cwd, mut pid) =
                    detect_agent_from_process(block.process.as_ref(), whitelist);
                if agent_name.is_none() && !status.app.is_empty() {
                    if let Some(matched) = lookup_agent(status.app, whitelist) {
                        agent_name = Some(matched);
                        if let Some(process) = &block.process {
                            if let Some(foreground) = &process.foreground {
                                cwd = foreground.cwd.as_str();
                                pid = 0;
                            }
                        }
                    }
                }
                let Some(agent_name) = agent_name else {
                    continue;
                };
                let mut project = basename(cwd);
                if project.is_empty() {
                    project = session_label.to_string();
                }
                let git_status = git.status(cwd);
                let title = resolve_title(
                    agent_name, block, &status, &project, host.local, pid, whitelist, agy,
                );
                let is_current =
                    host.local && active_window && window.focused_block_id == block.block_id;
                let mut search_key = String::with_capacity(
                    project.len()
                        + window_context.len()
                        + agent_name.len()
                        + title.len()
                        + status.msg.len()
                        + host.label.len()
                        + 32,
                );
                let _ = write!(
                    search_key,
                    "{} {} {} {} {} {} {}",
                    project,
                    window_context,
                    agent_name,
                    title,
                    status.state.as_str(),
                    status.msg,
                    host.label
                );
                search_key.make_ascii_lowercase();
                entries.push(Agent {
                    id: format!("{}|{}|{}", host.id, session.session_id, block.block_id),
                    host_id: host.id.clone(),
                    host_label: host.label.clone(),
                    local: host.local,
                    session_id: session.session_id.clone(),
                    session_label: session_label.to_string(),
                    window_id: window.window_id.clone(),
                    window_label: window.label.clone(),
                    block_id: block.block_id.clone(),
                    block_label: block.label.clone(),
                    project,
                    branch: git_status.branch,
                    branch_changes: git_status.changes,
                    agent: agent_name.to_string(),
                    title,
                    state: status.state,
                    kind: status.kind.to_string(),
                    progress: status.progress,
                    msg: status.msg.to_string(),
                    updated_at: status.updated_at.to_string(),
                    is_current,
                    search_key,
                    sort: SortKeys {
                        state_priority: status.priority,
                        local: host.local,
                        session_idx: s_idx,
                        window_idx: w_idx,
                        block_idx: b_idx,
                    },
                });
            }
        }
    }
    sort_agents(&mut entries);
    entries
}

fn record_state(raw: &str) -> AgentState {
    if raw.is_empty() {
        AgentState::Idle
    } else {
        AgentState::parse(raw)
    }
}

fn pick_best_status<'a>(info: Option<&'a StatusInfo>) -> ResolvedStatus<'a> {
    let Some(info) = info else {
        return unknown_status();
    };
    let mut best: Option<&StatusRecord> = None;
    let mut best_priority = u8::MAX;
    let mut best_time = "";
    for record in info.records.as_slice() {
        let state = record_state(&record.state);
        let priority = if state == AgentState::Unknown {
            state_priority(AgentState::Idle)
        } else {
            state_priority(state)
        };
        if priority < best_priority
            || (priority == best_priority && record.updated_at.as_str() > best_time)
        {
            best = Some(record);
            best_priority = priority;
            best_time = &record.updated_at;
        }
    }
    let Some(best) = best else {
        return unknown_status();
    };
    ResolvedStatus {
        state: record_state(&best.state),
        kind: &best.kind,
        progress: best.progress.map(half_away_from_zero),
        app: first_non_empty(&best.effective_app, &best.app),
        title: &best.title,
        msg: &best.msg,
        updated_at: &best.updated_at,
        priority: best_priority,
    }
}

fn unknown_status<'a>() -> ResolvedStatus<'a> {
    ResolvedStatus {
        state: AgentState::Unknown,
        priority: state_priority(AgentState::Unknown),
        ..ResolvedStatus::default()
    }
}

fn half_away_from_zero(value: f64) -> i32 {
    if value >= 0.0 {
        (value + 0.5) as i32
    } else {
        (value - 0.5) as i32
    }
}

fn detect_agent_from_process<'a>(
    info: Option<&'a ProcessInfo>,
    whitelist: &'a BTreeMap<String, String>,
) -> (Option<&'a str>, &'a str, i64) {
    let Some(info) = info else {
        return (None, "", 0);
    };
    if let Some(foreground) = &info.foreground {
        if let Some(agent) = match_process(foreground, whitelist) {
            return (Some(agent), &foreground.cwd, foreground.pid);
        }
    }
    for ancestor in info.ancestors.as_slice() {
        if let Some(agent) = match_process(ancestor, whitelist) {
            let mut cwd = ancestor.cwd.as_str();
            if cwd.is_empty() {
                if let Some(foreground) = &info.foreground {
                    cwd = &foreground.cwd;
                }
            }
            return (Some(agent), cwd, ancestor.pid);
        }
    }
    (None, "", 0)
}

fn match_process<'a>(
    entry: &ProcessEntry,
    whitelist: &'a BTreeMap<String, String>,
) -> Option<&'a str> {
    for raw in [
        &entry.argv0,
        &entry.name,
        &entry.script,
        &entry.invoked_path,
        &entry.path,
    ] {
        if raw.is_empty() {
            continue;
        }
        if let Some(matched) = lookup_agent(raw, whitelist) {
            return Some(matched);
        }
    }
    None
}

pub fn lookup_agent<'a>(raw: &str, whitelist: &'a BTreeMap<String, String>) -> Option<&'a str> {
    let token = proc_token(raw);
    if token.is_empty() {
        return None;
    }
    whitelist
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(token))
        .map(|(_, agent)| agent.as_str())
}

#[allow(clippy::too_many_arguments)]
fn resolve_title(
    agent_name: &str,
    block: &BlockData,
    status: &ResolvedStatus<'_>,
    project: &str,
    local: bool,
    pid: i64,
    whitelist: &BTreeMap<String, String>,
    agy: &mut AgyCache,
) -> String {
    if !block.label.is_empty() && block.label != "shell" {
        return block.label.clone();
    }
    if agent_name == "agy" && local && pid > 0 {
        let title = sanitize_inline(&agy.title(pid));
        if !title.is_empty() {
            return title;
        }
    }
    let term_title = block
        .terminal_title
        .as_ref()
        .map(|value| value.title.as_str())
        .unwrap_or("");
    if let Some(title) = task_title(term_title, agent_name, project) {
        if !title.is_empty() {
            return title;
        }
    }
    if let Some(matched) = lookup_agent(status.app, whitelist) {
        if matched == agent_name {
            if let Some(title) = task_title(status.title, agent_name, project) {
                if !title.is_empty() {
                    return title;
                }
            }
        }
    }
    agent_name.to_string()
}

pub fn task_title(raw: &str, agent_name: &str, project: &str) -> Option<String> {
    let mut text = raw.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(rest) = text.strip_prefix(['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'])
    {
        text = rest.trim_start();
    }
    if agent_name == "codex" {
        return Some(sanitize_inline(text)).filter(|title| !title.is_empty());
    }
    let names: Vec<&str> = match agent_name {
        "pi" => vec!["π", "pi"],
        "agy" => vec!["antigravity cli", "antigravity", "agy"],
        _ => vec![agent_name],
    };
    let lower = text.to_ascii_lowercase();
    'prefixes: for name in &names {
        for separator in [" - ", ": "] {
            let prefix = format!("{}{}", name.to_ascii_lowercase(), separator);
            if lower.starts_with(&prefix) {
                text = &text[name.chars().count() + separator.len()..];
                break 'prefixes;
            }
        }
    }
    if !project.is_empty() {
        let suffix = format!(" - {}", project);
        if let Some(rest) = text.strip_suffix(&suffix) {
            text = rest;
        }
    }
    let title = sanitize_inline(text);
    if title.is_empty() || title == project || title.starts_with('/') || title.starts_with("~/") {
        return None;
    }
    let lower_title = title.to_ascii_lowercase();
    if names.iter().any(|name| lower_title == *name) {
        return None;
    }
    Some(title)
}

pub fn sanitize_inline(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let collapsed: Vec<&str> = text.split_whitespace().collect();
    if collapsed.is_empty() {
        return String::new();
    }
    let joined = collapsed.join(" ");
    let count = joined.chars().count();
    if count > 96 {
        let prefix: String = joined.chars().take(93).collect();
        format!("{}...", prefix)
    } else {
        joined
    }
}

pub fn is_default_window_label(label: &str) -> bool {
    let Some(suffix) = label.strip_prefix("Window ") else {
        return false;
    };
    suffix.len() >= 6 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn format_state_detail(state: AgentState, progress: Option<i32>) -> String {
    match state {
        AgentState::Blocked => "Blocked".into(),
        AgentState::Working => match progress {
            Some(progress) => format!("Working {}%", progress),
            None => "Working".into(),
        },
        AgentState::Error => "Error".into(),
        AgentState::Done => "Done".into(),
        AgentState::Idle => "Idle".into(),
        AgentState::Unknown => "Unknown".into(),
    }
}

fn first_non_empty<'a>(left: &'a str, right: &'a str) -> &'a str {
    if left.is_empty() {
        right
    } else {
        left
    }
}

pub type AgentWhitelist = HashMap<String, String>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::{
        BlockData, CollectOutput, LuaList, ProcessEntry, ProcessInfo, SessionData, StatusInfo,
        StatusRecord, TerminalTitle, WindowData,
    };
    use crate::domain::Host;

    fn process(name: &str, cwd: &str, pid: i64) -> Option<ProcessInfo> {
        Some(ProcessInfo {
            foreground: Some(ProcessEntry {
                pid,
                argv0: format!("-{}", name),
                name: name.into(),
                script: String::new(),
                invoked_path: String::new(),
                path: String::new(),
                cwd: cwd.into(),
            }),
            ancestors: LuaList(Vec::new()),
        })
    }

    fn status(state: &str, updated_at: &str) -> Option<StatusInfo> {
        Some(StatusInfo {
            records: LuaList(vec![StatusRecord {
                state: state.into(),
                kind: String::new(),
                progress: Some(42.4),
                app: String::new(),
                effective_app: String::new(),
                title: String::new(),
                msg: String::new(),
                updated_at: updated_at.into(),
            }]),
        })
    }

    #[test]
    fn resolves_sorts_and_titles_agents() {
        let data = CollectOutput {
            sessions: LuaList(vec![SessionData {
                session_id: "s1".into(),
                label: "session".into(),
                active_window_id: "w1".into(),
                windows: LuaList(vec![WindowData {
                    window_id: "w1".into(),
                    label: "Window abcdef".into(),
                    focused_block_id: "b1".into(),
                    blocks: LuaList(vec![
                        BlockData {
                            block_id: "b1".into(),
                            label: "shell".into(),
                            process: process("claude", "/work/api", 1),
                            program_status: status("blocked", "2026-01-01T09:00:00Z"),
                            terminal_title: Some(TerminalTitle {
                                title: String::new(),
                            }),
                        },
                        BlockData {
                            block_id: "b2".into(),
                            label: "shell".into(),
                            process: process("pi", "/work/web", 2),
                            program_status: status("done", "2026-01-01T09:01:00Z"),
                            terminal_title: Some(TerminalTitle {
                                title: "π - fix login - web".into(),
                            }),
                        },
                    ]),
                }]),
            }]),
        };
        let host = Host::local("laptop");
        let mut git = GitCache::default();
        let mut agy = AgyCache::default();
        let agents = resolve_agents(&data, &host, None, &mut git, &mut agy);
        assert_eq!(agents.len(), 2);
        assert_eq!(agents[0].agent, "claude");
        assert_eq!(agents[0].state, AgentState::Blocked);
        assert_eq!(agents[0].project, "api");
        assert!(agents[0].is_current);
        assert_eq!(agents[1].title, "fix login");
        assert_eq!(agents[1].progress, Some(42));
    }

    #[test]
    fn parses_default_window_and_task_titles() {
        assert!(is_default_window_label("Window abc123"));
        assert!(!is_default_window_label("Window 12345"));
        assert_eq!(
            task_title("agy: custom task - app", "agy", "app").as_deref(),
            Some("custom task")
        );
        assert_eq!(
            task_title("/work", "codex", "app").as_deref(),
            Some("/work")
        );
    }
}
